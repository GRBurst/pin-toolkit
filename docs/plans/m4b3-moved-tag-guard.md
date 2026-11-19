# Plan: m4b3-moved-tag-guard
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->
Request: Implement milestone M4b-3 of docs/superpowers/specs/2026-11-09-pin-toolkit-design.md ("moved-tag guard + release dates"), following .superpowers/sdd/2026-11-13-m4b3/owner-decisions.md (Q1–Q4; Round 2 and Round 3 replace C1/C2 and fix the defaults): (1) a moved-tag guard for images AND components/includes: a pinned reference whose version now resolves to another id is classified `exact` | `floating` and gets the action `block` | `warn` | `quiet`; defaults git exact = block, image exact = warn, floating = quiet (one constant each); ordered regex rules on the full reference (first match wins); `--accept-moved` (block → warn for one run); env per conventions; `config show`; JSON reason; exit codes; `-v` shows quiet moves; (2) GitLab Releases API dates for undated tags (on by default, `release_age.releases`) and the still-undated fallback `release_age.undated = unknown | commit-date`; (3) the Q3 error text for a one-word comment read as a version. READ the "Design notes" section at the end of this file FIRST (behaviour table, decisions, snippets, scenario map, planted violations, Open for main). Base: branch m4b3 at f99aecd (worktree /home/pallon/projects/pin-ci-images.worktrees/m4b3; M4b-2 merged). One milestone, strictly sequential tasks.
Invariants:
  - Cargo env for every check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. T23 and T26 run `bash scripts/gate.sh`. One commit per task: `git -c commit.gpgsign=false commit`
  - RED first: a new symbol is first added as a stub (`todo!()`-free: `MoveClass::Floating`, `Verdict::Block(String::new())`, `Err("todo")`, an empty map, `false`) so the new tests compile and fail on an assertion. A test marked "guard (green at RED)" pins behaviour an earlier task already built: its planted violation is its red. Commit body: "red seen: <test>: <failure>" and "planted: <what> -> red seen"
  - Existing tests stay unchanged except those named again in their task with the reason. Mechanical field additions to struct literals (`notice: Notice::Plain` T4, `committed_unix` T10, `..Default::default()` on exhaustive `UpdatePolicy` literals T14) and new rows in existing table tests (T17–T21) are not behaviour changes; each such task lists the files in its commit body
  - Insta snapshots: exactly six existing snapshots change, none is added: T5 `crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-images-edge__pin__json.snap` (line 3 row gains the quiet `reason`); T6 `crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-components__pin__file.snap` (line 6 keeps `e3262f…`) and `crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-update-components__pin__{human,json}.snap` (line 6 `unresolved (tag moved: …)`, `new` null, summary pinned 4 / unresolved 1); T7 `crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-update-components__update__{human,json}.snap` (line 6 `updated` gains the reason `tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43; updated to 1.2.0`). Unchanged on purpose: `ci-images-edge__pin__{human,file}` (quiet hides the reason in human output; the re-pin still happens) and `ci-update-components__update__file`. SNAPCHECK = `test -z "$(git diff --name-only --diff-filter=MD f99aecd -- '*.snap' | grep -vE 'crates/pin-toolkit/tests/snapshots/fixture_snapshots__(ci-images-edge__pin__json|ci-update-components__(pin|update)__(human|json))\.snap$|crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-components__pin__file\.snap$')" && test -z "$(git diff --name-only --diff-filter=A f99aecd -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` (spelled out in every check that uses it)
  - JSON schema v1, `Status` values, the exit-code table and kind ids stay unchanged; no new JSON key. `reason` may now appear on `pinned`/`updated` rows (moved notices). Every existing reason text stays, except the Q3 extension (T8) of a comment-derived "not found"
  - One new direct dependency, `regex = "1"` in pin-core (T2): `regex 1.13.1` is already in Cargo.lock (wiremock dev-dep; `regex-automata`/`regex-syntax` are runtime deps via globset), so the Cargo.lock diff is the single line `"regex",` in pin-core's dependency list (complexity row in the gate). No other crate, no other lock change
  - Credentials: the release list is fetched only through `Ctx::gitlab_releases(host, project)`, after the host gate, with the same per-host client and credential as `Ctx::gitlab_resolve`/`gitlab_tags` (D37, D45); page URLs come from the client base URL only, never from a header or body (D71); bodies ≤ 8 MiB, ≤ 100 pages (D78). No URL found in a release (`_links`, `assets`, `evidences`) is ever requested. A release request is made only when `--update` ∧ `min_age_days > 0` ∧ `release_age.releases` (T13 review M1, orchestrator: no longer only when a candidate has no `created_at`)
  - Byte-exact edits unchanged: a blocked ref gets no edit; a warn/quiet re-pin is today's re-pin edit (token only)
  - Every default of the guard is one constant in `pin_core::moved` (`DEFAULT_GIT_EXACT`, `DEFAULT_IMAGE_EXACT`, `DEFAULT_FLOATING`); the toolkit fold, `config show` and README read or name them; each default has tests (T1 literal, T5 image, T6 git, T21 `config show`, T22 end to end)
  - Tests write only under target/, `.tmp/` or the existing scratch helpers (`repo()`, `scratch_copy`, `tmp_dir`). ci/smoke stays unchanged
  - README changes only in T25, the spec only in T26 (last). Existing README anchors stay (scripts/check-readme-anchors.sh). Production diff ≈ 620 lines; no task > 50 production lines

## M4b3: moved-tag guard (images, components, includes), Releases API dates and undated fallback, Q3 error text (≈ 620 production lines, ≈ 1400 test lines). (branch: milestone; depends: —)
Acceptance: every row of the behaviour table (Design notes §D) is executed by the check named in the scenario map (§E); with no configuration a moved git exact tag is `unresolved (tag moved: … — possible supply-chain attack; verify it, then re-run with --accept-moved)` with nothing written and exit 1 (also under `--check`), a moved image exact tag is re-pinned with a `pinned (tag moved: …)` row and one stderr warning, a moved floating ref (partial version, non-version tag, no tag, branch) is re-pinned with a plain `pinned` row, the reason in JSON and a `-v` note; rules (first match), `--accept-moved`, the three `PIN_TOOLKIT_MOVED_*` variables and `config show` work; `--update` with `--min-age-days N` fills undated GitLab tags from the release list (max of `created_at`, `released_at`), then optionally the commit date, then `release_age.unknown`; D37/D45/D71/D78 hold for the release list (credential guards + security review); a comment-derived not-found names the comment; only the six named snapshots change; README and spec as built; gate.sh green
- [x] M4b3.T1: pin-core new module `moved` (`crates/pin-core/src/moved.rs`, `pub mod moved;` in lib.rs, ungated): `MoveAction {Block, Warn, Quiet}` + `as_str`, `MoveFamily {Git, Image}`, `MoveClass {Exact, Floating}` + `MoveClass::of(Option<&str>)`, the three default constants, `short_id` (§F.1). Stubs: `of` → `Floating`, `short_id` → `id`. RED: unit tests in moved.rs `class_of_table` (§G.1), `short_id_table` (§G.1), `defaults_are_owner_round_3` (literal criterion: `DEFAULT_GIT_EXACT == Block`, `DEFAULT_IMAGE_EXACT == Warn`, `DEFAULT_FLOATING == Quiet`). GREEN: §F.1. Planted: (a) `>= 2` release parts for `Exact` -> class_of_table red (row `3.20`); (b) `of(None)` → `Exact` -> class_of_table red; (c) flip `DEFAULT_IMAGE_EXACT` to `Block` -> defaults_are_owner_round_3 red.
  files: crates/pin-core/src/moved.rs (new), crates/pin-core/src/lib.rs · forbidden: changing `ver::docker` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --lib moved::` · depends: —
- [x] M4b3.T2: `RuleSpec`, `MovedSpec` (+ `Default` from the constants), `MovedPolicy::compile` (regex), `MovedPolicy::spec`, `MovedPolicy::action(family, class, full_ref) -> (MoveAction, String)` (§F.1). Add `regex = "1"` to `[workspace.dependencies]` and `regex = { workspace = true }` to pin-core; Cargo.lock gains only the `"regex",` edge. Stub `action` → `(Block, String::new())`. RED: `compile_rejects_bad_regex` (`rules[1].match: invalid regex `(``: first bad rule, 0-based), `rule_beats_class_default`, `rules_first_match_wins` (two matching rules, the first decides; source `moved_tags.rules[0]`), `rule_match_is_unanchored_search` (`library/` matches `docker.io/library/alpine:3.20`), `accept_turns_block_into_warn_only` (source `--accept-moved`; Warn/Quiet unchanged), `action_matches_oracle` (property, exhaustive over family × class × git_exact × image_exact × floating × accept × rule ∈ {none, a matching rule with each action}: result = the §F.1 oracle written in the test as a `match` over the tuple, source included). Planted: (a) last match instead of first -> rules_first_match_wins red; (b) apply `accept` to `Quiet` too -> accept_turns_block_into_warn_only red; (c) use `image_exact` for git -> action_matches_oracle red.
  files: Cargo.toml, Cargo.lock, crates/pin-core/Cargo.toml, crates/pin-core/src/moved.rs · forbidden: any other Cargo.lock change; anchoring patterns implicitly · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --lib moved:: && test "$(git diff f99aecd -- Cargo.lock | grep -c '^[+-][^+-]')" = 1 && cargo build --locked -p pin-core --no-default-features` · depends: M4b3.T1
- [x] M4b3.T3: `report::Notice {Plain (default), Warn, Quiet}` (enum only), `moved::Move`, `moved::Verdict`, `MOVED_PREFIX`, `MovedPolicy::verdict(&Move) -> Verdict`, `MovedPolicy::bumped(&Move, to) -> (String, Notice)` (§F.1). Stubs: `Verdict::Block(String::new())`, `(String::new(), Notice::Plain)`. RED: `verdict_texts` (exact strings, §G.2), `verdict_kind_follows_action` (property over the T2 space: `Block` ⇔ `Verdict::Block`, `Warn` ⇔ `Repin{notice: Warn}`, `Quiet` ⇔ `Repin{notice: Quiet}`; every reason starts with `MOVED_PREFIX`), `bumped_never_blocks` (∀ actions: notice ∈ {Warn, Quiet}, Quiet iff the action is Quiet; text `…; updated to {to}`). Planted: (a) full ids in the head -> verdict_texts red; (b) `bumped` returns `Plain` for Block -> bumped_never_blocks red.
  files: crates/pin-core/src/moved.rs, crates/pin-core/src/report.rs · forbidden: `Row`/`Finding` fields (T4) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --lib moved::` · depends: M4b3.T2
- [x] M4b3.T4: Notice plumbing: `Finding.notice: Notice` (plugin.rs), `Row.notice: Notice` (`#[serde(skip)]`), `pin_file` copies it (run.rs ~1074; other `Row {`/`Finding {` literals in run.rs get `Notice::Plain`), `Report::render_human` omits ` ({reason})` when `notice == Quiet` (JSON keeps `reason`); `Row::reason` doc: "skipped/unresolved; also moved-tag notices on pinned/updated rows (M4b-3)". Every existing `Finding {`/`Row {` literal gains `notice: Notice::Plain` (policy.rs `base`, decide.rs `pin_inline_image`, run.rs; tests: report.rs ×7, fixture_properties.rs `row`/`finding`, e2e.rs `row`, pin-core tests/run_pin_file.rs, tests/run_routes.rs). RED: report.rs `human_hides_quiet_reason_json_keeps_it` (a quiet pinned row renders `pinned  old -> new  # ref`, its JSON has `"reason"`; Warn and Plain rows render `pinned (reason)`), tests/run_pin_file.rs `pin_file_keeps_notice` (a finding with `Notice::Warn` → the row's `notice`). Guard (green at RED): no snapshot changes. Planted: (a) `render_human` ignores `notice` -> human_hides_quiet_reason_json_keeps_it red; (b) `pin_file` sets `Notice::Plain` -> pin_file_keeps_notice red.
  files: crates/pin-core/src/{plugin.rs,report.rs,run.rs,oci/decide.rs}, crates/pin-gitlab-ci/src/policy.rs, crates/pin-core/tests/{run_pin_file.rs,run_routes.rs}, crates/pin-gitlab-ci/tests/{fixture_properties.rs,e2e.rs} · forbidden: behaviour changes; JSON keys · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit && git diff --quiet f99aecd -- '*.snap'` · depends: M4b3.T3
- [x] M4b3.T5: Images. `Ctx.moved: MovedPolicy` (pub, `MovedPolicy::default()` in `Ctx::new`) + `Ctx::with_moved(self, MovedPolicy) -> Self` (ungated); `ImageRef::canonical()` (§F.2); `decide_image`: after the `Current` check, a pinned digest that differs → `ctx.moved.verdict` (Block → `Err(reason)`, Repin → new variant `ImageDecision::Repin { digest, reason, notice }`); `pin_inline_image` maps `Repin` to `Pinned` + reason + notice. RED: image_ref.rs `canonical_table` (§G.3); tests/oci_decide.rs (wiremock, `head()` helper; Z = 64×`0`, D = the mocked digest) `moved_image_exact_default_warns` (`alpine:3.20.1@sha256:{Z}` → `Repin{notice: Warn}`, reason `tag moved: 3.20.1 was sha256:000000000000, now {short_id(D)}; re-pinned (moved_tags.image_exact = warn)`), `moved_image_floating_default_is_quiet` (`alpine:3.20@sha256:{Z}` → `Repin{notice: Quiet}`, source `moved_tags.floating = quiet`), `moved_image_untagged_is_floating` (`alpine@sha256:{Z}` → quiet, version shown `latest`), `moved_image_block_is_unresolved` (`image_exact = Block` → `Err` = the block text), `moved_image_rule_first_match` (rules `[^docker\.io/library/alpine: → quiet, ^docker\.io/ → block]` on `alpine:3.20.1@…` → quiet, source `moved_tags.rules[0]`), `moved_image_accept_turns_block_into_warn`, `moved_image_pinned_never_bumped_under_update` (update on, exact moved → the default verdict; no `/tags/list` request), `inline_moved_quiet_finding` (`pin_inline_image`, floating case: Pinned, one token edit = today's re-pin, `notice == Quiet`, reason set). Guard (green at RED): `decide_current_when_digest_matches`. Then `INSTA_UPDATE=always cargo test -p pin-toolkit --test fixture_snapshots` once: ONLY `fixture_snapshots__ci-images-edge__pin__json.snap` changes (line 3 gains `"reason": "tag moved: 3.20 was sha256:000000000000, now sha256:988c95f23779; re-pinned (moved_tags.floating = quiet)"`); review; reason: D80. Planted: (a) skip the moved check (today's silent re-pin) -> moved_image_exact_default_warns red; (b) `canonical` without `library/` -> moved_image_rule_first_match red; (c) `MoveClass::of(r.tag.as_deref())` replaced by `MoveClass::Exact` -> moved_image_floating_default_is_quiet red.
  files: crates/pin-core/src/{run.rs,oci/decide.rs,oci/image_ref.rs}, crates/pin-core/tests/oci_decide.rs, crates/pin-toolkit/tests/snapshots/fixture_snapshots__ci-images-edge__pin__json.snap · forbidden: the update branch of `decide_image`; any other snapshot · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit && test -z "$(git diff --name-only f99aecd -- '*.snap' | grep -v 'fixture_snapshots__ci-images-edge__pin__json.snap$')"` · depends: M4b3.T4
- [x] M4b3.T6: Components/includes, pin path (§F.3 steps 1–2): `decide_ref` gains `moved: &MovedPolicy` and `full: &str` (component `{host}/{project}/{name}`, include `{primary}/{project}`); a pinned SHA whose comment resolves elsewhere → `moved.verdict` (Block → `Err(reason)` → `unresolved`; Repin → `RefDecision::Pin { sha, note: Some((reason, notice)) }`); `written` sets `reason`/`notice`. Call sites pass `&ctx.moved`. RED (plugin.rs, fakes; S(p,r) and SHA0 as today): `default_git_exact_blocks` (component `gitlab.com/g/p/c@{SHA0}  # 1.0.0` and include `ref: {SHA0}  # v1.2.3`, default Ctx → Unresolved, reason = the block text, no edits, `new == None`), `default_git_floating_is_quiet` (include `ref: {SHA0}  # main` and component `@{SHA0}  # main` → Pinned, today's edit, `notice == Quiet`, reason `…; re-pinned (moved_tags.floating = quiet)`), `git_floating_version_tag_is_quiet` (include on g/p `ref: {SHA0}  # v1` → Pinned, quiet), `git_rule_and_accept` (rule `^gitlab\.com/g/p@` → warn on the include: notice Warn, source `moved_tags.rules[0]`; `accept` on the component: notice Warn, source `--accept-moved`; full refs `gitlab.com/g/p@v1.2.3`, `gitlab.com/g/p/c@1.0.0`). Guard: `repin_component_matching_comment_is_ok`. Changed existing tests (reason: owner Q1/Round 3, D80): plugin.rs `repin_component_moved_tag_is_pinned` → renamed `repin_component_moved_exact_tag_is_blocked` (Unresolved, no edit); `repin_include_flow_comment` (`# v1.2.3` is exact) → Ctx `.with_moved(accept)`, same edit, asserts source `--accept-moved` (still proves the comment after `}` is read); pin-toolkit component_updates.rs `check_verifies_comment_against_sha` → `--check --json` exit 1 with row 1 `unresolved` and reason prefix `tag moved: `, a plain run exits 1 and leaves the file byte-identical, `--check` again exits 1 (the repair returns in T22 as `accept_moved_repairs_then_check_is_clean`). Then `INSTA_UPDATE=always` once for both fixture_snapshots: exactly `pin-gitlab-ci …ci-update-components__pin__file.snap` (line 6 keeps its token) and `pin-toolkit …ci-update-components__pin__{human,json}.snap` (line 6 `unresolved (tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43 — possible supply-chain attack; verify it, then re-run with --accept-moved)`, json `new: null`, summary `pinned: 4, ok: 7, updated: 0, skipped: 1, unresolved: 1`). Fixture properties stay green (idempotence counts settled rows only). Planted: (a) verdict also when the SHA matches -> repin_component_matching_comment_is_ok red; (b) `MoveFamily::Image` for git -> default_git_exact_blocks red (image exact = warn); (c) full ref without `@{version}` -> git_rule_and_accept red.
  files: crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs, crates/pin-toolkit/tests/component_updates.rs, the three snapshots named · forbidden: the update branch of `decide_ref` (T7); gate order; other snapshots · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit && test -z "$(git diff --name-only f99aecd -- '*.snap' | grep -vE 'ci-images-edge__pin__json|ci-update-components__pin__(file|human|json)')"` · depends: M4b3.T5
- [x] M4b3.T7: Components/includes, update path (§F.3 step 3, D82): `Pick::To(v)` with a moved current → `RefDecision::Update { …, note: Some(moved.bumped(m, v)) }`; `Pick::Blocked(r)` with a moved current → the T6 verdict (block → unresolved; warn/quiet → re-pin the current); without a move as today. RED (plugin.rs): `update_away_from_moved_exact_warns` (`moved@{SHA0}  # 1.1.0` on g/p, `--update` → Updated to 1.2.0, notice Warn, reason `tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43; updated to 1.2.0`), `update_away_from_moved_floating_is_quiet` (rule `^gitlab\.com/g/p/` → quiet → Updated, notice Quiet), `update_age_blocked_moved_exact_is_unresolved` (`age_ctx` d=400 → Unresolved with the block text, not `skipped (release age …)`), `update_age_blocked_moved_warn_repins_current` (same with `git_exact = Warn` → Pinned to S(g%2Fp,1.1.0), notice Warn), `update_age_blocked_unmoved_still_skips` (guard: `same@{S(g%2Fp,1.1.0)}  # 1.1.0`, d=400 → `skipped (release age: no candidate ≥ 400d)` as today). Guards (green at RED): the M4b-2 update/age tests in plugin.rs; component_updates.rs `update_modes_rows_and_exit`, `update_then_check_is_clean`. Then `INSTA_UPDATE=always cargo test -p pin-toolkit --test fixture_snapshots` once: exactly `…ci-update-components__update__{human,json}.snap` change (line 6 reason added; status, `new`, summary unchanged). Planted: (a) drop the moved check on `Blocked` -> update_age_blocked_moved_exact_is_unresolved red; (b) `bumped` note not attached -> update_away_from_moved_exact_warns red.
  files: crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs, the two snapshots named · forbidden: changing `pick_dated`; other snapshots · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit && test -z "$(git diff --name-only --diff-filter=MD f99aecd -- '*.snap' | grep -vE 'crates/pin-toolkit/tests/snapshots/fixture_snapshots__(ci-images-edge__pin__json|ci-update-components__(pin|update)__(human|json))\.snap$|crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-components__pin__file\.snap$')" && test -z "$(git diff --name-only --diff-filter=A f99aecd -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: M4b3.T6
- [x] M4b3.T8: Q3 text (D85). `pin_core::git::REF_NOT_FOUND: &str = "not found (no tag or branch)"`; gitlab.rs `not_found()` formats with it (text unchanged); policy.rs `comment_hint(e, cur)` (§F.3) appends ` — the comment "# {v}" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line` iff `cur.pinned.is_some()` and `e.ends_with(REF_NOT_FOUND)`. RED (plugin.rs): `comment_typo_explains_why` (component `@{SHA0}  # TODO` and include `ref: {SHA0}  # TODO` on g/p → Unresolved, reason = `g/p:TODO not found (no tag or branch) — the comment "# TODO" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line`), `unpinned_not_found_has_no_hint` (`component: gitlab.com/g/missing/c@1.0.0` → the client text alone), `comment_other_errors_have_no_hint` (`@{SHA0}  # 1.0.0` with a Ctx whose GitLab client points at a dropped `MockServer`'s URI → `gitlab api: network error: …` without the hint). Changed existing test (reason: Q3): `repin_comment_not_found_is_unresolved` expects the hinted text. Planted: (a) hint on every error -> comment_other_errors_have_no_hint red; (b) hint also for unpinned tokens -> unpinned_not_found_has_no_hint red.
  files: crates/pin-core/src/{git.rs,gitlab.rs}, crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: changing the client's texts · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features gitlab && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit` · depends: M4b3.T7
- [x] M4b3.T9: REFACTOR gitlab.rs: extract the paging loop of `tags` into `get_all_pages(&self, url: impl Fn(u32) -> String, list: &str, noun: &str) -> Result<Option<Vec<String>>, GitLabError>` (§F.4; `Ok(None)` = 404 on page 1; texts `more than 10000 {noun}`, `gitlab api: {list} page {n} not found`, malformed as today); `tags` = pages → `parse_tags`, `None` → `{project} not found`. No behaviour change. Evidence (commit body): `cargo test -p pin-core --all-features gitlab` and `cargo test -p pin-gitlab-ci --test plugin --test e2e_components` pass before and after with identical counts; `git diff --stat` touches gitlab.rs only. Planted: stop after page 1 in the helper -> `tags_follow_x_next_page` red; revert.
  files: crates/pin-core/src/gitlab.rs · forbidden: changing any error text, the query string, the caps · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features gitlab && cargo test -p pin-gitlab-ci --test plugin --test e2e_components` · depends: M4b3.T8
- [x] M4b3.T10: `git::Tag.committed_unix: Option<i64>` from the tag list's `commit.committed_date` (null/missing/unparseable → None; never an error). The `Tag {` literals in gitlab.rs gain the field. RED: gitlab.rs `tags_committed_date_parsed` (item with `commit.committed_date` "2020-01-01T00:00:00Z" → Some(1577836800); missing → None; `"x"` → None, the page still parses). Planted: read `commit.created_at` -> tags_committed_date_parsed red (the mock sets a different `commit.created_at`).
  files: crates/pin-core/src/{git.rs,gitlab.rs} · forbidden: making the field required · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features gitlab:: && cargo test -p pin-gitlab-ci` · depends: M4b3.T9
- [x] M4b3.T11: `GitLabClient::releases(&self, project) -> Result<BTreeMap<String, i64>, GitLabError>` over `get_all_pages` (§F.4, D83). Stub `Ok(BTreeMap::new())`. RED: wiremock unit tests in gitlab.rs (§G.4): `releases_query_and_paging` (matchers `order_by=created_at`, `sort=desc`, `per_page=100`, `page=n`; 3 pages via `x-next-page`), `releases_date_is_the_later_of_created_and_released` (backdated historical release → created_at; upcoming → released_at; one present → it; neither/unparseable → no entry), `releases_404_first_page_is_empty`, `releases_404_later_page_is_an_error` (`gitlab api: release list page 2 not found`), `releases_malformed_bodies` (`{}`, `[{"name":"a"}]`, `[{"tag_name":1}]` → `gitlab api: malformed response`), `releases_page_cap` (`x-next-page: 101` → `more than 10000 releases`), `releases_never_follow_server_urls` (items carry `_links.self`, `assets.links[].url`, `assets.sources[].url`, `evidences[].filepath`, and page 1 a `Link` header, all pointing at a second MockServer B; B gets 0 requests), `releases_send_the_token_header` (PRIVATE-TOKEN and JOB-TOKEN variants), `releases_body_cap` (a page > 8 MiB → `gitlab api: response larger than 8 MiB`), `releases_dot_project_no_request`. Plus tests/redirects.rs `gitlab_releases_redirect_cross_origin_not_followed` (as `gitlab_redirect_cross_origin_not_followed`, path `/projects/g%2Fp/releases`). Planted: (a) `released_at` only -> releases_date_is_the_later_of_created_and_released red; (b) 404 on page 1 as an error -> releases_404_first_page_is_empty red; (c) request `_links.self` once -> releases_never_follow_server_urls red.
  files: crates/pin-core/src/gitlab.rs, crates/pin-core/tests/redirects.rs · forbidden: a second HTTP client; reading any field besides `tag_name`, `created_at`, `released_at`; building a URL from a response · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features gitlab:: && cargo test -p pin-core --all-features --test redirects` · depends: M4b3.T10
- [x] M4b3.T12: `Ctx::gitlab_releases(&self, host: Option<&str>, project) -> Result<BTreeMap<String, i64>, String>`, memo `gitlab_releases: Memo<(String, String), Result<…, String>>` (`#[cfg(feature = "gitlab")]`), errors cached, D45 via `not_trusted` (§F.4). Stub `Err("todo".into())`. RED: run.rs unit tests next to the M4b-2 tag-list memo tests: `gitlab_releases_memoised_per_host_and_project` (`.expect(1)` per host; a second host gets its own request), `gitlab_releases_error_cached`, `gitlab_releases_untrusted_host_names_the_global_config`; tests/gitlab_hosts.rs `releases_job_token_only_reaches_ci_server_host` (as `job_token_only_reaches_ci_server_host`, with `forbid(&other, "JOB-TOKEN")`, over `gitlab_releases`) and `releases_private_token_only_reaches_primary`. Planted: (a) memo key by project only -> memoised test red; (b) the primary client for every host -> releases_job_token_only_reaches_ci_server_host red.
  files: crates/pin-core/src/run.rs, crates/pin-core/tests/gitlab_hosts.rs · forbidden: changing `gitlab_resolve`/`gitlab_tags` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features run:: && cargo test -p pin-core --all-features --test gitlab_hosts` · depends: M4b3.T11
- [x] M4b3.T13: SECURITY REVIEW CHECKPOINT (no product code; Review required). Spawn a `review` card (Opus: `model: "anthropic/claude-opus-5-5"`) on `git diff <T8 commit>..HEAD -- crates/pin-core` (T9–T12) with the checklist of Design notes §K. Record the findings in `.superpowers/sdd/2026-11-13-m4b3/security-review.md` as a table `| id | severity | finding | status |` (ids `H1`, `M1`, `L1`, `N1`; status `open`/`fixed <commit>`/`carried`). Each High/Medium becomes a fix commit `M4b3.T13-fix: …` (RED test first) before T14; Low/Nit are `carried` to T26's §14.1. Gate for continuing: no High/Medium `open`.
  files: .superpowers/sdd/2026-11-13-m4b3/security-review.md (new) · forbidden: starting T14 with an open High/Medium · check: `F=/home/pallon/projects/pin-ci-images.worktrees/m4b3/.superpowers/sdd/2026-11-13-m4b3/security-review.md && test -s $F && ! grep -qE '^\| *[HM][0-9]+ *\|.*\| *open *\|' $F` · depends: M4b3.T12
- [x] M4b3.T14: `UpdatePolicy.releases: bool` (default true: `derive(Default)` replaced by a manual `impl Default`), `UpdatePolicy.undated: Undated {Unknown (default), CommitDate}` (run.rs); pure `ver::age::needs_dates`, `ver::age::fill_dates` (§F.5). Exhaustive `UpdatePolicy {` literals gain `..Default::default()` (pin-gitlab-ci tests/common/driver.rs:108, pin-core ver/age.rs test `policy()`, tests/oci_decide.rs:191); toolkit `Effective::fold` sets both from `UpdatePolicy::default()` for now (T19 adds layers). Stubs `false` / no-op. RED (age.rs): `update_policy_defaults` (`releases == true`, `undated == Unknown`), `needs_dates_matches_brute_force` (∀ cur ∈ C, d ∈ {0, 14}, m ∈ {f, t}, every undated-mask over the M4b-2 §G.2 tag set T: `needs_dates` ⇔ d > 0 ∧ ∃ undated t eligible for cur, with M4b-2 §G.2's brute-force `eligible`), `fill_dates_keeps_known_dates` (∀ fills: known dates unchanged; unknown filled iff the source answers). Planted: (a) ignore `min_age_days` -> needs_dates_matches_brute_force red; (b) fill overwrites known dates -> fill_dates_keeps_known_dates red.
  files: crates/pin-core/src/{run.rs,ver/age.rs}, crates/pin-core/tests/oci_decide.rs, crates/pin-gitlab-ci/tests/common/driver.rs, crates/pin-toolkit/src/config/mod.rs · forbidden: `pick_dated` changes · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit` · depends: M4b3.T13
- [x] M4b3.T15: Test infra: FakeGitLab serves `GET /projects/{p}/releases` (paged like the tag list from `fake_releases(p)`; a project not in the table → `[]`; `g%2Fbrokenrel` → 500) and tag-list items gain `commit.committed_date` from `fake_commit_date(p, name)` (default TAG_OLD); new projects `g%2Frel`, `g%2Fbrokenrel` (§G.5). `fake_tag_list` keeps its signature. Guard (green at RED): every existing pin-gitlab-ci and pin-toolkit test (existing age tests now request releases for g%2Fv/g%2Flight and get `[]`: same picks). If an existing test counts GitLab requests under the age guard and turns red, STOP and report (none found by the planner). New test plugin.rs `fake_releases_and_commit_dates` (`ctx.gitlab_releases(None, "g/rel")` equals the table's max dates; each `g/rel` tag's `committed_unix` equals the table). Planted: drop `released_at` from the fake -> fake_releases_and_commit_dates red.
  files: crates/pin-gitlab-ci/tests/common/mod.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: production changes; changing existing fake answers · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit` · depends: M4b3.T14
- [x] M4b3.T16: `decide_ref` fills dates (§F.3 step 4, D83, D84): `needs_dates` → `releases` (`ctx.gitlab_releases`, error `releases: {e}`) → `undated == CommitDate` (`Tag.committed_unix`) → `pick_dated` as today. RED (plugin.rs; `age_ctx` gains `releases`/`undated` parameters via a new `dates_ctx`; NOW = `age_now()`): `release_dates_fill_undated_tags` (§G.5 literal rows), `release_dates_match_oracle` (property ∀ releases ∈ {on, off} × undated ∈ {Unknown, CommitDate} × unknown ∈ {Allow, Block} × d ∈ {0, 14}: the written version = `pick_dated(cur, oracle_fill(settings), …)`, `oracle_fill` written in the test from the fake tables in the order created_at → release → commit date), `releases_requested_only_when_needed` (request paths: d=0 → no `/releases`; g/p (every candidate dated) → none; `releases=false` → none; two g/rel refs in one file → exactly one `/releases` request), `release_list_error_is_unresolved` (`g/brokenrel` → `unresolved (releases: gitlab api: 500 Internal Server Error)`). Planted: (a) commit date before the release date -> release_dates_fill_undated_tags red (row on + commit-date + Block); (b) request releases without `needs_dates` -> releases_requested_only_when_needed red; (c) fill with `released_at` only (re-apply T11's plant) -> release_dates_match_oracle red.
  files: crates/pin-gitlab-ci/src/policy.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: changing `pick_dated`; requests for dated candidates · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-gitlab-ci && INSTA_UPDATE=no cargo test -p pin-toolkit && test -z "$(git diff --name-only --diff-filter=MD f99aecd -- '*.snap' | grep -vE 'crates/pin-toolkit/tests/snapshots/fixture_snapshots__(ci-images-edge__pin__json|ci-update-components__(pin|update)__(human|json))\.snap$|crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-components__pin__file\.snap$')" && test -z "$(git diff --name-only --diff-filter=A f99aecd -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: M4b3.T15
- [x] M4b3.T17: Toolkit config, repo file: `[moved_tags] git_exact | image_exact | floating = "block"|"warn"|"quiet"`, `rules = [{ match = '<regex>', action = "…" }]` (`deny_unknown_fields`, both rule keys required) (§F.6); Layer fields `moved_git_exact`, `moved_image_exact`, `moved_floating`, `moved_rules` (replace), `accept_moved`; `Effective.moved: MovedSpec` folded over `MovedSpec::default()`; the regexes validated with `MovedPolicy::compile` → `{path}: moved_tags.{e}`. RED: repo.rs `repo_moved_tags_parse` (all keys → Layer); `repo_rejects` gains rows (reason: new keys): `git_exact = "allow"` (serde unknown variant), unknown key `[moved_tags] exact = …`, a rule without `action`, `match = '('` → `{p}: moved_tags.rules[0].match: invalid regex `(``; config/mod.rs `fields()` gains rows `moved_git_exact`, `moved_image_exact`, `moved_floating`, `moved_rules`, `accept_moved` (reason: P-prec over the new fields; defaults read from the constants); `fold_moved_defaults_are_the_constants`. Planted: (a) concatenate `rules` across layers -> fold_scalars_last_wins red (row moved_rules); (b) skip the regex check -> repo_rejects red.
  files: crates/pin-toolkit/src/config/{mod.rs,repo.rs} · forbidden: global-file keys (`[moved_tags]` is repo-only; global.rs unchanged) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib config::` · depends: M4b3.T16
- [x] M4b3.T18: Env + CLI for moved tags: `PIN_TOOLKIT_MOVED_GIT_EXACT`, `PIN_TOOLKIT_MOVED_IMAGE_EXACT`, `PIN_TOOLKIT_MOVED_FLOATING` (`block`/`warn`/`quiet`, case-insensitive; bad → `{VAR}: expected block, warn or quiet, got "{v}"`), added to `KNOWN_VARS`; `--accept-moved` (presence-only, global) → `accept_moved: Some(true)`; no env twin (D81). RED: env.rs `env_vars_map_to_fields` and `env_rejects_bad_values` gain rows (reason: new variables); new `env_moved_vars_are_known` (`unknown_vars` of the three is empty); cli.rs `cli_flags_map_to_layer` gains `--accept-moved`. Planted: leave them out of `KNOWN_VARS` -> env_moved_vars_are_known red.
  files: crates/pin-toolkit/src/config/env.rs, crates/pin-toolkit/src/cli.rs · forbidden: `PIN_TOOLKIT_ACCEPT_MOVED` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib` · depends: M4b3.T17
- [x] M4b3.T19: Toolkit config for release dates: `[release_age] releases = true|false`, `undated = "unknown"|"commit-date"`; env `PIN_TOOLKIT_RELEASE_AGE_RELEASES` (boolean), `PIN_TOOLKIT_RELEASE_AGE_UNDATED` (`{VAR}: expected unknown or commit-date, got "{v}"`); Layer `releases`, `undated`; fold over `UpdatePolicy::default()`. RED: repo.rs `repo_release_age_dates_parse` + a `repo_rejects` row (`undated = "commit"`); `fields()` rows `releases`, `undated`; env rows. Planted: fold `releases` default `false` -> the fields() row red (its default expectation reads `UpdatePolicy::default().releases`).
  files: crates/pin-toolkit/src/config/{mod.rs,repo.rs,env.rs} · forbidden: a CLI flag for these · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib` · depends: M4b3.T18
- [x] M4b3.T20: Verbosity (subset of the projects-policy design §10.1): `-v`/`--verbose` (presence-only, global), env `PIN_TOOLKIT_VERBOSITY` = `default`|`verbose` (`{VAR}: expected default or verbose, got "{v}"`), `Layer.verbosity: Option<Verbosity>`, `Effective.verbose: bool`; not a repo/global key. RED: cli.rs `cli_flags_map_to_layer` rows `-v` and `--verbose`; env rows; `fields()` row `verbosity`; `verbose_flag_parses_short_and_long` (`-V` still prints the version). Planted: map `-v` to nothing -> the cli row red.
  files: crates/pin-toolkit/src/{cli.rs,config/mod.rs,config/env.rs} · forbidden: `quiet`/`debug` levels; changing `--debug` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib` · depends: M4b3.T19
- [x] M4b3.T21: `config show` (§F.7): after `release-age.unknown` the lines `release-age.releases`, `release-age.undated`, `moved-tags.git-exact`, `moved-tags.image-exact`, `moved-tags.floating`, `moved-tags.rules` (TOML inline array as `toml::Value` renders it), `moved-tags.accept`; after `json` the line `verbosity`; origins as every scalar (`rules`: the highest setting layer). Changed existing tests (reason: new `config show` lines, D81/D83/D84): show.rs `renders_defaults`, `renders_set_values_and_files`, `origin_defaults`, `origin_scalars_name_the_highest_layer`; tests/cli.rs `config_show_prints_defaults`, `config_show_prints_global_and_repo_values`, `config_show_origin_defaults`, `config_show_origin_global_repo_env_cli`, `config_show_origin_cli_over_env_repo_global` (each inserts the new lines at their place; default values `true`, `unknown`, `block`, `warn`, `quiet`, `[]`, `false`, `default` — the three default constants at the toolkit surface). New: show.rs `renders_moved_rules_and_origins` (repo rules + env floating + cli accept → `moved-tags.rules = [{ action = "warn", match = "^docker\\.io/library/" }]  # repo`, `moved-tags.floating = warn  # env`, `moved-tags.accept = true  # cli`). Planted: print `moved-tags.image-exact` from `git_exact` -> renders_defaults red.
  files: crates/pin-toolkit/src/show.rs, crates/pin-toolkit/tests/cli.rs · forbidden: reordering existing lines · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --lib show:: && cargo test -p pin-toolkit --test cli` · depends: M4b3.T20
- [x] M4b3.T22: Wiring and output (lib.rs, §F.8): `Ctx::new(…).with_moved(MovedPolicy::compile(eff.moved.clone()).map_err(Fatal)?)`; stderr: notes (`pin-toolkit: note: {file}:{line}: {reason}` for `Notice::Quiet` rows, only when `eff.verbose`) before the per-file error lines, warnings (`pin-toolkit: warning: {file}:{line}: {reason}` for `Notice::Warn` rows, always) after them; escaped; both modes (human, `--json`); exit code unchanged. New crates/pin-toolkit/tests/moved_tags.rs (`#![cfg(feature = "gitlab-ci")]`, `common` + `support` as component_updates.rs; file in §G.6): `defaults_per_source_and_class` (plain run: exit 1; exact image `pinned (tag moved: 3.20.1 … (moved_tags.image_exact = warn))` + exactly one stderr warning; floating image, untagged image and branch include `pinned` without reason in human output; exact component `unresolved (… --accept-moved)`, its line byte-identical; every other moved line re-pinned to the fake ids), `json_reason_marks_every_move` (property: ∀ `--json` rows: `reason` starts with `tag moved: ` ⇔ the row's line is in the moved set of §G.6), `check_exits_1_and_writes_nothing`, `verbose_prints_quiet_notes` (`-v`: three notes then the warning; `PIN_TOOLKIT_VERBOSITY=verbose` gives the same stderr; stdout identical to the run without `-v`), `accept_moved_repairs_then_check_is_clean` (`--accept-moved`: component re-pinned, source `--accept-moved`, exit 0, two warnings; then `--check` exit 0, all `ok`), `rules_first_match_wins_end_to_end` (repo `rules = [{ match = '^gitlab\.com/g/p/c@', action = "quiet" }, { match = '^gitlab\.com/', action = "block" }]` → component quiet re-pin, include `gitlab.com/g/p@main` unresolved), `env_overrides_class_defaults` (`PIN_TOOLKIT_MOVED_IMAGE_EXACT=block` → the exact image unresolved; `PIN_TOOLKIT_MOVED_FLOATING=warn` → three more warnings), `bad_rule_regex_is_fatal` (exit 2, stdout empty, stderr `pin-toolkit: .pin-toolkit.toml: moved_tags.rules[0].match: invalid regex `(``). Changed existing test (reason: warnings now go to stderr): pin-toolkit tests/fixture_snapshots.rs `toolkit()` — `assert_eq!(out.stderr, "")` becomes "every stderr line starts with `pin-toolkit: warning: ` and contains `: tag moved: `" (only `ci-update-components` update mode prints one). Planted: (a) warnings for quiet rows -> defaults_per_source_and_class red; (b) no `with_moved` -> rules_first_match_wins_end_to_end red; (c) notes without `-v` -> defaults_per_source_and_class red.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/moved_tags.rs (new), crates/pin-toolkit/tests/fixture_snapshots.rs · forbidden: stdout depending on verbosity; JSON keys · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit && test -z "$(git diff --name-only --diff-filter=MD f99aecd -- '*.snap' | grep -vE 'crates/pin-toolkit/tests/snapshots/fixture_snapshots__(ci-images-edge__pin__json|ci-update-components__(pin|update)__(human|json))\.snap$|crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-components__pin__file\.snap$')" && test -z "$(git diff --name-only --diff-filter=A f99aecd -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: M4b3.T21
- [x] M4b3.T23: tests/credentials.rs guards for the release list (green at RED), with a new helper `tags_and_releases(server, p, header)` (single tag 200, tag list `[1.1.0 created_at null, 1.0.0 dated]`, releases `[]`, each answered only with the header when given): `release_list_job_token_only_to_ci_server_host` (A = `CI_SERVER_HOST` with `CI_JOB_TOKEN=jt`, component on A, include on B primary; args `--gitlab-host B --update --min-age-days 14`; A's `/projects/g%2Fq/releases` carries `JOB-TOKEN: jt`; `forbid(&b, "JOB-TOKEN")`; B's `/releases` requested without it), `release_list_untrusted_host_names_the_global_config` (component on unbound B; list ok, releases 401 → `unresolved (releases: {B}: not trusted for credentials — bind it in {xdg}/pin-toolkit/config.toml)`; `GITLAB_TOKEN` set, `forbid(&b, "PRIVATE-TOKEN")`), `release_list_bound_token_only_to_bound_host`, `release_list_not_requested_unless_needed` (table: no `--min-age-days`; `PIN_TOOLKIT_RELEASE_AGE_RELEASES=false`; a fully dated list → 0 `/releases` requests on A and B), `release_list_skipped_for_disabled_host` (host gate first: 0 requests). Planted: in `Ctx::gitlab_releases` use the primary client for every host -> release_list_job_token_only_to_ci_server_host red. Then the gate.
  files: crates/pin-toolkit/tests/credentials.rs · forbidden: production changes; changing existing tests or helpers · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit --test credentials && bash scripts/gate.sh` · depends: M4b3.T22
- [x] M4b3.T24: Opt-in live test in crates/pin-gitlab-ci/tests/live.rs (gate `PIN_CI_LIVE=1`, else notice + pass): `live_gitlab_component_releases` — anonymous Ctx on gitlab.com: `gitlab_releases(None, "components/secret-detection")` is non-empty (catalog components are published as releases), every key is a name of `gitlab_tags(None, same)`, every date ≤ now. Planted: assert it empty -> red when run live (record "live not run" in the commit body if offline: coverage gap).
  files: crates/pin-gitlab-ci/tests/live.rs · forbidden: running live by default; tokens · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-gitlab-ci --test live && { PIN_CI_LIVE=1 cargo test -p pin-gitlab-ci --test live live_gitlab_component_releases || echo 'M4b3.T24: live run failed or offline (coverage gap; owner runs it)'; }` · depends: M4b3.T23
- [x] M4b3.T25: README.md (§H.1 lists every place): new `### Moved tags` under `## Plugin: gitlab-ci` (before `### Components & includes`): classes, the defaults (git exact block, image exact warn, floating quiet; why: tj-actions 2025 vs Docker rebuilds), actions, rules with the `docker.io/library` example, `--accept-moved`, env, `-v`, the JSON marker `tag moved: `, exit codes; Options rows `--accept-moved`, `-v, --verbose`; `.pin-toolkit.toml` example `[moved_tags]` and the two `[release_age]` keys; `### Environment` the six variables; `### config show` example lines; `### Release age guard` Releases API + `undated`; `### Tag updates` "already pinned" bullet → link to Moved tags; `### Components & includes` "Re-pin and `--check`" (exact block, floating quiet, Q3 text); `### Report` reason on pinned/updated rows; a "Behaviour changes (M4b-3)" note. Planted: `bash scripts/check-readme-anchors.sh` red on a link `[x](#moved-tag)`; revert.
  files: README.md · forbidden: renaming headings; spec edits · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/check-readme-anchors.sh && grep -qF '### Moved tags' README.md && grep -qF -- '--accept-moved' README.md && grep -qF 'PIN_TOOLKIT_MOVED_IMAGE_EXACT' README.md && grep -qF 'release-age.undated = unknown' README.md && grep -qF 'tag moved: ' README.md` · depends: M4b3.T24
- [x] M4b3.T26: Spec as built (docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, texts in §H.2): header line 5; §6.5 as-built note (block → `unresolved`; warn/quiet → `pinned` with a notice); §6.8 as built (Releases API, undated); new §6.10 "Moved references (M4b-3)"; §7.1 TOML example + env list + "As built (M4b-3)" bullet; §10 new row M4b-3 after M4b-2 and the D34 order; D14 gains "M4b-3: a moved exact git tag blocks (D80)"; rows D80–D85; §14.1 carry-overs from T13's Low/Nit findings and the release-body-size risk. Then the gate.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md · forbidden: renumbering decisions; editing the variable/policy designs (other branch) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && S=docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && for d in 79 80 81 82 83 84; do grep -q "^| D$d " $S || exit 1; done && grep -q '^| M4b-3 | done' $S && grep -q '^### 6.10 ' $S && test -z "$(git diff --name-only --diff-filter=MD f99aecd -- '*.snap' | grep -vE 'crates/pin-toolkit/tests/snapshots/fixture_snapshots__(ci-images-edge__pin__json|ci-update-components__(pin|update)__(human|json))\.snap$|crates/pin-gitlab-ci/tests/snapshots/fixture_snapshots__ci-update-components__pin__file\.snap$')" && test -z "$(git diff --name-only --diff-filter=A f99aecd -- '*.snap')" && bash scripts/gate.sh` · depends: M4b3.T25

## Design notes (not router tasks; read first)

### A. Motivation

Owner Q1: a pinned reference whose tag or version now points elsewhere must not be re-pinned silently: a moved git version tag is the tj-actions/changed-files attack (March 2025). Today images re-pin `tag@sha256:old` silently, and M4b-2 (D75) re-pins components/includes the same way. Rounds 2–3 refine it: tags that move by nature (floating: `3.20`, `latest`, no tag, branches) refresh quietly; exact versions are judged per source — git exact tags block, image exact tags warn (Docker rebuilds even `1.2.3`; Renovate treats it as a digest update) — with ordered regex rules and a per-run `--accept-moved`. Owner Q2 / C5: lightweight GitLab tags have no date, so the release-age guard asks the Releases API (default on) and can fall back to the commit date. Owner Q3: a one-word comment read as a version keeps failing loudly, but says why.

### B. Approach (shape of the diff)

- pin-core `moved.rs` (new, pure): classes, actions, the three default constants, rules (regex), verdict and reason texts. `report.rs`/`plugin.rs`/`run.rs`: `Notice` on `Finding` and `Row` (human output hides quiet reasons). `run.rs`: `Ctx.moved` + `with_moved`; `UpdatePolicy.{releases, undated}`; `Ctx::gitlab_releases` memo. `oci/decide.rs` + `image_ref.rs`: the image moved check, `ImageRef::canonical`. `gitlab.rs`: paging helper (refactor), `Tag.committed_unix`, `GitLabClient::releases`. `ver/age.rs`: `needs_dates`, `fill_dates`. `git.rs`: `REF_NOT_FOUND`.
- pin-gitlab-ci `policy.rs`: `decide_ref` takes `&MovedPolicy` + the full-ref prefix; moved verdicts on the pin path, notices on the update path, date filling, the Q3 hint; `written` carries reason/notice.
- pin-toolkit: config (`[moved_tags]`, `[release_age] releases/undated`, env, `--accept-moved`, `-v`), `config show`, lib.rs wiring and stderr notes/warnings.
- Tests: pin-core units (class table, action oracle, verdict texts, wiremock releases, memo, credentials), image decide tests, plugin tests, FakeGitLab releases, toolkit e2e `moved_tags.rs`, credential guards, live opt-in. Then README, spec.

### Integration with reg-tags-cap (main, before T13)

- The branch was rebased onto `reg-tags-cap` (9ecdd92), which adds `pin_core::run::Limits` (`[limits]`) and took decision **D79**. M4b-3's decisions are renumbered **D79–D84 → D80–D85** in this plan and in the code comments written so far; T26 writes them as D80–D85 (the owner-decision file keeps its own numbering).
- `get_all_pages(url, list)` (no `noun`) applies the client's `Limits`, the same as the tag list does: page cap `tag_list_pages` → `more than {N} pages (limits.tag-list-pages)`; total body cap `tag_list_bytes()` → `{list}: larger than {N} MiB in total (limits.tag-list-mib)`; per-body cap `response_bytes()` in `get_page` → `gitlab api: response larger than {N} MiB (limits.response-mib)`. Where T9/T11 and §F.4/§K name `more than 10000 {noun}`, `x-next-page: 101`, 100 pages or 8 MiB, read these limits instead. Extra tests: `releases_total_cap_is_loud` and `releases_pages_are_configurable` (gitlab.rs).

### Amendments after the T13 security review (orchestrator)

Review: `.superpowers/sdd/2026-11-13-m4b3/code-review-t13.md` (main checkout); table in `security-review.md`.
- M1 (T14/T16): a candidate with a release dates as max(tag `created_at`, release date) (`ver::age::merge_release_dates`); the release date stays max(`created_at`, `released_at`) (C.10). Releases are fetched whenever `update.enabled ∧ parse(cur) ∧ min_age_days > 0 ∧ release_age.releases` (`ver::age::wants_release_dates`), replacing `needs_dates`; C.12/C.13 amended. Consequences: T16 `releases_requested_only_when_needed` expects one request for the fully dated g/p (not none); T23 `release_list_not_requested_unless_needed` drops the "fully dated list" row (it now asks once). Residual risk (§14.1): a backdated annotated tag WITHOUT a release still dates by its tagger date.
- M2 (own commit before T14): `Docker-Content-Digest` accepted only as `sha256:` + 64 lowercase hex (`oci::image_ref::is_sha256_digest`), else `unresolved (malformed Docker-Content-Digest at {path})`.
- L1: a 403 on the release list → `not readable (403) — the token needs read access to releases, or set release_age.releases = false` (row `unresolved (releases: …)`); 404 on page 1 stays "no release dates".
- L3: `MoveClass::of` reads `V1.2.3` and an alphabetic prefix ending in `-`/`_` before a full version (`release-1.2.3`, `release_1.2.3`) as exact.
- N2: `parse_rfc3339_unix` rejects signed fields. N3: the merge gives every entry of a name the max with its release; no rows added. L2 carried (§14.1), N1 accepted.

### Amendments after the final review (orchestrator)

Review: `.superpowers/sdd/2026-11-13-m4b3/code-review-final.md` (main checkout).
- M1 → C.8/D82: under `--update`, a moved current whose action is Block blocks the bump too (`MovedPolicy::bumped` → `Err(the verdict's block text)`): row `unresolved (tag moved: …)`, nothing written, exit 1; `--accept-moved` (Block → Warn) releases it and the bump proceeds as before with a warning. Warn/Quiet unchanged. Snapshots `ci-update-components__update__{human,json}` (toolkit) and `ci-update-components__update__file` (pin-gitlab-ci) change on the moved line.
- L2: the release list is asked only when `pick_latest_stable(cur, names) ≠ cur` (policy.rs `decide_ref`); the max-date rule for candidates is unchanged. Tests: `release_list_not_needed_at_the_newest_tag` (403 on releases, at the newest → `ok`/`pinned`, 0 requests), a row in `releases_requested_only_when_needed`.
- L3: `ver::age::fill_dates(tags, dates)` takes the dates positionally (zip with the tag list, one pass); a name listed twice takes each entry's own commit date. Test: `fill_dates_is_positional`.
- L1: README ("Moved tags", "Environment") says the `PIN_TOOLKIT_MOVED_*` variables and `--accept-moved` can weaken the guard; a run prints one stderr warning per env value weaker than its default and for `--accept-moved` (`config::guard_weakened`, `MoveAction::weaker_than`); the repository file stays silent. Tests: `weakening_env_or_cli_warns`, `weaker_than_orders_block_warn_quiet`; `accept_moved_repairs_then_check_is_clean` gains the line.
- N1: README "Moved tags" says "never re-pinned without a record" (a floating move re-pins quietly: JSON reason, `-v` note).
- N2: a 401/403 is `Lookup::Denied(status)` (gitlab.rs `get_page`), and `get_all_pages` takes `denied: Fn(u16) -> String`; the release list maps 403 to `RELEASES_FORBIDDEN` without comparing texts. Guard: `releases_403_names_both_fixes`.
- N3: `MovedPolicy::compile` keeps the reason: ``rules[i].match: invalid regex `p`: {reason}`` (the last line of the `regex::Error`, without `error: `). Tests: `compile_rejects_bad_regex`, `compile_names_the_regex_reason` (size limit), `repo_rejects`, `bad_rule_regex_is_fatal`.
- N4: `releases_date_is_the_later_of_created_and_released` gains a page with a `tag_name` listed twice in both orders (later date wins).
- N5: `verbose_prints_quiet_notes` also checks that `--json -v` and `--json` give identical stdout.
- N6: stays in spec §14.1 (no change).

### C. Decisions

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| 1 | Class `exact` ⇔ `ver::docker::parse(v)` has ≥ 3 release parts (any `v`/prerelease/suffix); everything else `floating` — one rule for images and git (`v1`, `v1.2` git tags are floating) | Round 2 ("3 numeric parts"); git `v1` major tags move by convention (GitHub-Action style) | every git version tag exact: blocks routine `v1` moves; a per-source class rule: two rules to document |
| 2 | Action per (family, class): constants `DEFAULT_GIT_EXACT = Block`, `DEFAULT_IMAGE_EXACT = Warn`, `DEFAULT_FLOATING = Quiet`; config keys mirror them 1:1 (`git_exact`, `image_exact`, `floating`) | owner round 3; "each default one constant"; one key per constant keeps `config show` and the tests 1:1 | one `exact` key for both families: cannot express round 3's split; defaults as a built-in rule list: hides them in data |
| 3 | `block` → row `unresolved (tag moved: …)`, no edit | exit 1 in plain and `--check` runs comes from the existing table; no new status (schema v1) | a new `blocked` status: summary/JSON schema change and every snapshot; `skipped`: exit 0 hides an attack |
| 4 | `warn`/`quiet` → row `pinned` (today's re-pin edit) with `reason` + `Notice`; human output hides quiet reasons; warnings and `-v` notes on stderr | Round 2 transport; stdout independent of verbosity (projects-policy design PA4); JSON always carries the reason | reason only on stderr: JSON loses it; a new JSON key (`moved: {…}`): schema addition, 17 literal sites, overlaps the policy design's `reason_class` |
| 5 | Machine-readable marker = the reason prefix `tag moved: ` with a fixed grammar (§F.1) | no schema change; the prefix is one pin-core constant | structured key (see 4) — deferred to the policy design (Open for main 9) |
| 6 | Rules: ordered, unanchored regex search over the full reference, first match wins over the class setting; `accept` applied after (Block → Warn) | Round 2; users anchor with `^`…`$` (the owner's example is `^docker\.io/library/`) | implicit anchoring: surprises users of the example; `ignore`-style wildcards: the owner asked for regex |
| 7 | Full reference: images `ImageRef::canonical()` = `{host or docker.io}/{api_repo}:{effective tag}`; components `{host}/{project}/{name}@{version}`; includes `{primary}/{project}@{version}` | the owner's example matches `docker.io/library/…` for `alpine`; git refs read as written | the token as written (`alpine:3.20`): the example rule would never match short names |
| 8 | `--update` (D82, amended by final review M1, orchestrator): a = Block blocks the bump too (the block row, nothing written; `--accept-moved` releases it); otherwise a bump away from a moved current writes the new tag (not a re-pin of the moved one) and the move is reported with notice Warn (Quiet iff the action is Quiet). A release-age `Blocked` with a moved current → the moved verdict (block → unresolved) | a moved tag is never silently re-pinned (owner Q1): in the tj-actions case every tag (the candidate too) points at the attacker's commit, and a new tag can carry a forged tagger date; a skip would hide the move with exit 0 | a bump that never blocks (this row before M1: the tj-actions case passed with exit 0 and one warning); M4b-2's skip: silent |
| 9 | Releases: the LIST endpoint `GET /projects/:id/releases?order_by=created_at&sort=desc&per_page=100&page=n`, all pages via `x-next-page`, ≤ 100 pages, ≤ 8 MiB/page, memo `(host, project)` | ≤ 100 requests per project whatever the number of undated candidates (typically 1); the reviewed D76/D78 paging code; a 404 is unambiguous | `GET /projects/:id/releases/:tag_name`: one request per undated candidate (unbounded under `release_age.unknown = block` with many lightweight tags: a 404 each), a per-tag memo, a server-supplied tag name in a URL path |
| 10 | Release date = max(`created_at`, `released_at`) | `released_at` is user-set: a "historical release" backdates it (a fresh release looks old — the attack the guard exists for); `created_at` is server-set; an upcoming release (`released_at` in the future) stays young | `released_at` alone (owner's wording): bypassable — Open for main 3 |
| 11 | 404 on release page 1 → no release dates (they stay unknown); any other failure → `unresolved (releases: …)` | the project exists (its tag list answered), so 404 = releases not visible; fail loud otherwise (§11); `release_age.releases = false` is the escape hatch | 404 as an error: projects with releases off could never update under the guard |
| 12 | Undated fallback `release_age.undated = unknown (default) \| commit-date`; precedence (T13 review M1, orchestrator): a release present → max(tag `created_at`, release date); else tag `created_at` → commit date (opt-in) → `release_age.unknown` | C5; the commit date is author-controlled, so opt-in only; M1: an annotated tag's `created_at` is the client-set tagger date, so a backdated tag must not outrank a fresh (server-set) release — the later date wins | commit date first: weaker than the release; a third value `block`/`allow`: duplicates `release_age.unknown`; release only for undated tags (the original C.12): a backdated annotated tag skips `min_age` |
| 13 | Release requests when `update.enabled ∧ parse(cur) ∧ min_age_days > 0 ∧ releases` (T13 review M1, orchestrator: `needs_dates` dropped; `ver::age::wants_release_dates`), one memoised list per (host, project) per run | C5; zero new requests for every existing configuration without the guard; M1 needs the release of dated candidates too | `needs_dates` (only when a candidate is undated): misses the backdated annotated tag; always fetch with the tag list: a request per project per update run |
| 14 | Q3: the hint only for a comment-derived version whose error ends with `git::REF_NOT_FOUND` | the case the owner named; other errors (network, D45) are not about the comment | the hint on every error: misleading on a network error; a literal copied into policy.rs: drift — hence one constant |
| 15 | `-v`/`PIN_TOOLKIT_VERBOSITY` (`default`/`verbose`) now, a subset of the projects-policy levels; no repo/global key | Round 2 needs `-v`; the policy design's names, so it extends them | a bespoke `--show-moved`: a second verbosity concept |
| 16 | No env twin for `--accept-moved` | forcing must be a deliberate per-run choice; a CI variable would disable the guard for every pipeline silently | `PIN_TOOLKIT_ACCEPT_MOVED`: convention, but the footgun above (Open for main 6) |
| 17 | `[moved_tags]` and the new `[release_age]` keys: repo, env, CLI layers only, like `[update]`/`[release_age]` today | the global config accepts no policy (M5e', policy design PN4) | global keys: a machine-wide weakening of the guard |
| 18 | `decide_ref` gets `&MovedPolicy` as a parameter (as `&UpdatePolicy`, M4b-2 decision 11) | the policy design's `Decision` replaces both later at two call sites | read `ctx.moved` inside |

### Gate (repository invariants, applied to M4b-3)

| Principle | Result |
|---|---|
| RED first; stubs for new symbols | PASS: T1–T3, T5, T11, T12, T14 stub; T6–T8, T16–T22 red on assertions |
| Planted violation per new check | PASS: every task; guards (T15, T23) have plants |
| Existing tests unchanged except named | PASS: T6 (3 tests), T8 (1), T21 (9 `config show` tests), T22 (fixture harness stderr); table extensions T17–T20; literal fields T4/T10/T14; reasons stated |
| Insta snapshots unchanged except named | PASS: six named files (T5, T6, T7), none added; SNAPCHECK in T7, T16, T22, T26 |
| stdout/JSON v1/exit codes unchanged | PASS: no key, status or code; `reason` now also on pinned/updated rows (documented, D80) |
| pin-core never reads the process env | PASS |
| No new crates/deps | VIOLATION: `regex` becomes a direct pin-core dependency (complexity row 1) |
| Credentials stay on their origin (D37/D45/D71/D78) | PASS: same per-host client; page URLs from the base; no response URL; caps; T11, T12, T23 guards; T13 review |
| No secret in output | PASS: tokens only in headers; reasons are ids, versions and client texts |
| No real sleeps | PASS: fixed `now_unix`; far-future dates |
| No std Mutex across await | PASS: memo as today |
| Tests write under target/ or scratch helpers | PASS |
| Spec at the end; README in its task; anchors kept | PASS: T25, T26 |
| > 50 production lines split | PASS: largest T5/T6/T22 ≈ 45 |

Complexity tracking:

| # | Need | Simpler alternative rejected |
|---|---|---|
| 1 | Ordered regex rules on the full reference (owner Round 2) | `RefPatterns` wildcards (`*`, `?`, the `ignore` syntax, no dependency): no alternation, classes or anchors; the owner asked for regex. Cost: one direct dependency already in Cargo.lock; `regex-automata`/`regex-syntax` are already linked through globset |

### Files to read first (implementer)

crates/pin-core/src/oci/decide.rs, oci/image_ref.rs, run.rs (`UpdatePolicy`, `Memos`, `Ctx::new`, `gitlab_tags`, `not_trusted`, `pin_file` ~1035–1100, memo tests ~1200), report.rs (`Row`, `render_human`, tests), plugin.rs (`Finding`), gitlab.rs (whole: `tags`, `get_page`, `parse_tags`, tests from ~560), git.rs, ver/age.rs (`pick_dated` + tests), ver/docker.rs (`parse`, `pick_latest_stable`); crates/pin-gitlab-ci/src/policy.rs (whole), tests/plugin.rs (~600–1300: `component_ctx`, `age_ctx`, re-pin, update, age tests), tests/common/mod.rs (FakeGitLab, FakeRegistry, `fake_tag_list`, `check_idempotent`), tests/fixture_properties.rs; crates/pin-toolkit/src/lib.rs (`run_mode`, `error_lines`), cli.rs, config/{mod.rs,repo.rs,env.rs,global.rs}, show.rs; tests/{component_updates.rs,credentials.rs,fixture_snapshots.rs,cli.rs,support/mod.rs}; crates/pin-core/tests/{oci_decide.rs,gitlab_hosts.rs,redirects.rs,run_pin_file.rs}; README `## Usage`, `### .pin-toolkit.toml`, `### config show`, `### Environment`, `### Report`, `### Exit codes`, `## Plugin: gitlab-ci`; spec §6.4, §6.5, §6.8, §7.1, D14, D37, D45, D71, D75–D78; owner-decisions.md (all rounds); the projects-policy design §10.1–§10.4 (worktree `vars`) for the verbosity names; https://docs.gitlab.com/api/releases/ (fields, job-token auth, historical/upcoming releases).

### Type checking

rustc + clippy `-D warnings` over the feature matrix (gate.sh). Expected rejections: (1) T4's `notice` field breaks every `Finding {`/`Row {` literal (listed); (2) T10's `committed_unix` breaks the `Tag {` literals; (3) T14 replaces `#[derive(Default)]` on `UpdatePolicy` by a manual impl; the exhaustive literals (driver.rs, age.rs `policy()`, oci_decide.rs:191) need `..Default::default()`; (4) `moved` is ungated, so `regex` is an unconditional pin-core dependency and `cargo clippy -p pin-core --no-default-features` must stay green (T2 builds it); (5) `ImageDecision::Repin` is a new variant: `pin_inline_image`'s match must handle it (the non-exhaustive-match error is the intended guide); (6) `Ctx::gitlab_releases` and its memo are `#[cfg(feature = "gitlab")]`; `UpdatePolicy`/`Undated` are ungated; (7) `MovedPolicy` holds `regex::Regex` (no `PartialEq`): `Effective` stores `MovedSpec` (derives `PartialEq`); only lib.rs compiles it.

### Testing strategy per layer

- pin-core units: class table, action oracle (exhaustive property), verdict texts and kinds, `bumped` (T1–T3); notice rendering (T4); `canonical` (T5); paging refactor evidence, committed date, the release client with wiremock (T9–T11); release memo/D45 (T12); `needs_dates`/`fill_dates` properties (T14). Pure or local mocks.
- pin-core integration (tests/): image decisions under every default and override (oci_decide.rs, T5); per-host credentials of the release list (gitlab_hosts.rs, T12); D71 redirects (redirects.rs, T11); `pin_file` notice (T4).
- Plugin integration (pin-gitlab-ci tests/plugin.rs, FakeGitLab): git defaults, rules, accept (T6), update interplay (T7), Q3 (T8), release/commit dates incl. a property over all settings (T16).
- Fixture layer: existing fixtures in pin/update mode; the six snapshot diffs (T5–T7) reviewed row by row; every fixture property stays green (blocked rows are not "settled", so idempotence holds).
- Toolkit config units: repo/env/cli/fold/show (T17–T21).
- Toolkit e2e: moved_tags.rs (defaults end to end, exit codes, `--check`, `-v`, rules, env, accept, fatal regex, JSON marker) (T22); credentials.rs release-list guards (T23); component_updates.rs (T6 change; T7 guards).
- Live (`PIN_CI_LIVE`): the gitlab.com release list (T24), opt-in.
- Shell smoke (ci/smoke): N/A — it runs the released image; unchanged. After the next release its pinned branch include refreshes quietly (floating), so the smoke's second `--check` behaves as after M4b-2.

### D. Behaviour table (after today's gates — unparseable, templated host/reference, host gate, catalog-managed — unchanged and first)

Moved := the ref is pinned (image digest / component-include SHA with a usable version comment, D75) ∧ resolve(version) ≠ the pinned id. Class by §C.1; action a = the first matching rule, else the (family, class) setting; `--accept-moved`: Block → Warn.

| Ref | Mode | Requests | Row | Written | stderr |
|---|---|---|---|---|---|
| pinned, resolve = pinned | any | resolve | `ok` | — | — |
| moved, a = Block | pin, `--check`, `--update` (with or without a bump; final review M1) | resolve | `unresolved (tag moved: V was O, now N — possible supply-chain attack; verify it, then re-run with --accept-moved)` | nothing | — |
| moved, a = Warn | same | resolve | `pinned (tag moved: V was O, now N; re-pinned (SRC))` | token → new id (today's re-pin) | `pin-toolkit: warning: F:L: <reason>` |
| moved, a = Quiet | same | resolve | `pinned` (human, no reason); JSON `reason` as for Warn | token → new id | `-v`: `pin-toolkit: note: F:L: <reason>` |
| git moved, a ≠ Block, `--update` picks t ≠ V | update | resolve, list (+ releases per D83) | `updated (tag moved: V was O, now N; updated to t)`, notice Warn (Quiet iff a = Quiet) | token → SHA(t), comment item → t | a warning (Warn) / a `-v` note (Quiet) |
| git moved, `--update` age-`Blocked` | update | resolve, list | the moved row of a (block/warn/quiet) | as that row | as that row |
| git unmoved, age-`Blocked` | update | resolve, list | `skipped (release age …)` (as today) | — | — |
| image pinned and moved, `--update` | update | resolve only (pinned images are never bumped) | the moved row of a | as that row | as that row |
| comment-derived version not found | any | resolve | `unresolved (<client text> — the comment "# v" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line)` | — | — |
| update, guard on, an undated candidate | update | list, releases (if on; once per (host, project)) | pick over dates filled created_at → release → commit date (if `commit-date`) → `release_age.unknown` | as M4b-2 | — |
| release list error (not a 404 on page 1) | update | list, releases | `unresolved (releases: <text>)` | — | — |

SRC ∈ {`moved_tags.git_exact = warn|quiet`, `moved_tags.image_exact = warn|quiet`, `moved_tags.floating = warn|quiet`, `moved_tags.rules[i]`, `--accept-moved`}. O, N = `short_id` (12 hex, `sha256:` kept). V = the version (`latest` for an untagged image). `--check` exits 1 on `pinned`/`updated`/`unresolved` as today.

### E. Scenario coverage (scenario → the one check)

| Scenario | Check |
|---|---|
| exact vs floating (images and git) | `class_of_table` |
| default constants (literal) | `defaults_are_owner_round_3` |
| default git exact = block (plugin) | `default_git_exact_blocks` |
| default image exact = warn (decide) | `moved_image_exact_default_warns` |
| default floating = quiet (image; git) | `moved_image_floating_default_is_quiet`; `default_git_floating_is_quiet` |
| untagged image is floating | `moved_image_untagged_is_floating` |
| git `v1` tag is floating | `git_floating_version_tag_is_quiet` |
| all defaults end to end, stderr, exit | `defaults_per_source_and_class` |
| defaults at the config surface | `renders_defaults`, `config_show_prints_defaults` (T21) |
| rule beats class; first match wins; unanchored | `rule_beats_class_default`, `rules_first_match_wins`, `rule_match_is_unanchored_search`, `rules_first_match_wins_end_to_end` |
| `--accept-moved` | `accept_turns_block_into_warn_only`, `moved_image_accept_turns_block_into_warn`, `git_rule_and_accept`, `accept_moved_repairs_then_check_is_clean` |
| action oracle over the whole space | `action_matches_oracle`, `verdict_kind_follows_action` |
| reason texts / machine marker | `verdict_texts`, `json_reason_marks_every_move` |
| human hides the quiet reason, JSON keeps it | `human_hides_quiet_reason_json_keeps_it` |
| `-v` notes, env equivalence, stdout stable | `verbose_prints_quiet_notes` |
| `--check` exit 1, nothing written | `check_exits_1_and_writes_nothing`, `check_verifies_comment_against_sha` |
| pinned images never bumped | `moved_image_pinned_never_bumped_under_update` |
| update away from a moved tag (C4/D82, final review M1) | `update_away_from_moved_exact_is_unresolved`, `update_away_from_moved_exact_accepted_warns`, `update_away_from_moved_floating_is_quiet`, `bumped_blocks_iff_action_blocks`, `update_blocks_when_every_tag_moved`, `update_blocks_bump_to_a_new_tag` |
| age-blocked + moved | `update_age_blocked_moved_exact_is_unresolved`, `update_age_blocked_moved_warn_repins_current`, `update_age_blocked_unmoved_still_skips` |
| Q3 text; no hint otherwise | `comment_typo_explains_why`, `unpinned_not_found_has_no_hint`, `comment_other_errors_have_no_hint` |
| config: repo keys, errors, layers, env, CLI | `repo_moved_tags_parse`, `repo_rejects`, `fields()`/`fold_scalars_last_wins`, `env_vars_map_to_fields`, `env_rejects_bad_values`, `env_moved_vars_are_known`, `cli_flags_map_to_layer`, `repo_release_age_dates_parse`, `verbose_flag_parses_short_and_long` |
| invalid regex is fatal | `compile_rejects_bad_regex`, `bad_rule_regex_is_fatal` |
| env overrides | `env_overrides_class_defaults` |
| release list query, paging, caps, body cap | `releases_query_and_paging`, `releases_page_cap`, `releases_body_cap` |
| release date choice | `releases_date_is_the_later_of_created_and_released` |
| 404 semantics, malformed | `releases_404_first_page_is_empty`, `releases_404_later_page_is_an_error`, `releases_malformed_bodies` |
| no server URL followed; D71 redirect | `releases_never_follow_server_urls`, `gitlab_releases_redirect_cross_origin_not_followed` |
| memo, D45, per-host credentials | `gitlab_releases_memoised_per_host_and_project`, `gitlab_releases_error_cached`, `gitlab_releases_untrusted_host_names_the_global_config`, `releases_job_token_only_reaches_ci_server_host`, `releases_private_token_only_reaches_primary`, `release_list_*` (T23) |
| committed date | `tags_committed_date_parsed` |
| needs/fill dates | `needs_dates_matches_brute_force`, `fill_dates_keeps_known_dates` |
| precedence of date sources; requests only when needed | `release_dates_fill_undated_tags`, `release_dates_match_oracle`, `releases_requested_only_when_needed` |
| release list error | `release_list_error_is_unresolved` |
| six snapshot diffs | T5/T6/T7 reviews + SNAPCHECK |
| real gitlab.com releases | `live_gitlab_component_releases` (opt-in) |
| README / spec | T25/T26 greps, anchors |

### Properties

- P-action: ∀ (family, class, three settings, accept, rule): `action` = the table oracle (T2); P-verdict: verdict kind ⇔ action, every reason starts with `MOVED_PREFIX` (T3); P-bump: `bumped` blocks iff the action is Block, with the verdict's text (final review M1; was: never blocks).
- P-needs: `needs_dates` ⇔ d > 0 ∧ ∃ undated eligible candidate (brute force, T14); P-fill: known dates never change.
- P-dates: ∀ settings: written version = `pick_dated` over the oracle fill (T16); expectations computed from the fake tables, not literals.
- P-json-marker: ∀ toolkit rows: `reason` starts with `tag moved: ` ⇔ moved (T22).
- P-stdout-verbosity: stdout(`-v`) = stdout(default) (T22).
- P-no-request: no `/releases` request unless needed (T16, T23).
- The existing fixture properties (byte-exact, idempotent, comments, CRLF, spans) over all fixtures in both modes stay green.
- Literals only where they are the criterion: the three default constants (T1, T21), reason texts (T3, T5, T6, T8), stderr lines (T22), fatal texts.

### F. Snippets

F.1 `crates/pin-core/src/moved.rs`:

```rust
//! Moved references (M4b-3, spec §6.10, D80–D82): a pinned reference whose
//! version now resolves to another id. Pure: no I/O.

use crate::report::Notice;

/// What a run does with a moved reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveAction { Block, Warn, Quiet }

impl MoveAction {
    pub fn as_str(self) -> &'static str {
        match self { Self::Block => "block", Self::Warn => "warn", Self::Quiet => "quiet" }
    }
}

/// Where the reference's id comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveFamily { Git, Image }

/// `Exact` = a full version (≥ 3 numeric release parts after an optional
/// `v`, any prerelease/suffix); `Floating` = everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveClass { Exact, Floating }

impl MoveClass {
    /// `None` = no tag (an image without one): floating.
    pub fn of(version: Option<&str>) -> Self {
        match version.and_then(crate::ver::docker::parse) {
            Some(v) if v.release.len() >= 3 => Self::Exact,
            _ => Self::Floating,
        }
    }
}

/// Owner round 3 (D80). One constant per default; the toolkit fold,
/// `config show` and the README take them from here.
pub const DEFAULT_GIT_EXACT: MoveAction = MoveAction::Block;
pub const DEFAULT_IMAGE_EXACT: MoveAction = MoveAction::Warn;
pub const DEFAULT_FLOATING: MoveAction = MoveAction::Quiet;

/// The machine-readable start of every moved reason (D80).
pub const MOVED_PREFIX: &str = "tag moved: ";

/// One `[moved_tags] rules` entry as configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSpec { pub pattern: String, pub action: MoveAction }

/// The settings as configured (pure data: `Effective`, `config show`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedSpec {
    pub git_exact: MoveAction,
    pub image_exact: MoveAction,
    pub floating: MoveAction,
    pub rules: Vec<RuleSpec>,
    /// `--accept-moved`: `Block` → `Warn` for this run.
    pub accept: bool,
}

impl Default for MovedSpec {
    fn default() -> Self {
        Self { git_exact: DEFAULT_GIT_EXACT, image_exact: DEFAULT_IMAGE_EXACT,
               floating: DEFAULT_FLOATING, rules: Vec::new(), accept: false }
    }
}

/// [`MovedSpec`] with its rules compiled.
#[derive(Debug, Clone, Default)]
pub struct MovedPolicy { spec: MovedSpec, rules: Vec<regex::Regex> }

/// One moved reference.
pub struct Move<'a> {
    pub family: MoveFamily,
    pub class: MoveClass,
    /// What rules match (§C.7).
    pub full_ref: &'a str,
    /// Shown: the tag/version (`latest` for an untagged image).
    pub version: &'a str,
    pub old: &'a str,
    pub new: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict { Block(String), Repin { reason: String, notice: Notice } }

impl MovedPolicy {
    /// `Err` names the first bad rule: ``rules[{i}].match: invalid regex `{p}` ``.
    pub fn compile(spec: MovedSpec) -> Result<Self, String> {
        let rules = spec.rules.iter().enumerate()
            .map(|(i, r)| regex::Regex::new(&r.pattern)
                .map_err(|_| format!("rules[{i}].match: invalid regex `{}`", r.pattern)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { spec, rules })
    }

    pub fn spec(&self) -> &MovedSpec { &self.spec }

    /// The action and its source: the first rule whose regex matches
    /// `full_ref` (unanchored search), else the (family, class) setting;
    /// then `accept` turns `Block` into `Warn`.
    pub fn action(&self, family: MoveFamily, class: MoveClass, full_ref: &str) -> (MoveAction, String) {
        let (a, src) = match self.rules.iter().position(|re| re.is_match(full_ref)) {
            Some(i) => (self.spec.rules[i].action, format!("moved_tags.rules[{i}]")),
            None => {
                let (key, a) = match (class, family) {
                    (MoveClass::Floating, _) => ("floating", self.spec.floating),
                    (MoveClass::Exact, MoveFamily::Git) => ("git_exact", self.spec.git_exact),
                    (MoveClass::Exact, MoveFamily::Image) => ("image_exact", self.spec.image_exact),
                };
                (a, format!("moved_tags.{key} = {}", a.as_str()))
            }
        };
        if self.spec.accept && a == MoveAction::Block {
            (MoveAction::Warn, "--accept-moved".to_string())
        } else {
            (a, src)
        }
    }

    pub fn verdict(&self, m: &Move<'_>) -> Verdict {
        let head = head(m);
        match self.action(m.family, m.class, m.full_ref) {
            (MoveAction::Block, _) => Verdict::Block(format!(
                "{head} — possible supply-chain attack; verify it, then re-run with --accept-moved")),
            (a, src) => Verdict::Repin {
                reason: format!("{head}; re-pinned ({src})"),
                notice: if a == MoveAction::Quiet { Notice::Quiet } else { Notice::Warn },
            },
        }
    }

    /// `--update` leaves the moved `m` for tag `to` (D82): never blocks.
    pub fn bumped(&self, m: &Move<'_>, to: &str) -> (String, Notice) {
        let (a, _) = self.action(m.family, m.class, m.full_ref);
        (format!("{}; updated to {to}", head(m)),
         if a == MoveAction::Quiet { Notice::Quiet } else { Notice::Warn })
    }
}

/// `tag moved: {version} was {old}, now {new}` (short ids).
fn head(m: &Move<'_>) -> String {
    format!("{MOVED_PREFIX}{} was {}, now {}", m.version, short_id(m.old), short_id(m.new))
}

/// `sha256:` + 12 hex of a digest, 12 chars of a commit SHA; shorter ids whole.
pub fn short_id(id: &str) -> &str {
    let keep = if id.starts_with("sha256:") { 7 + 12 } else { 12 };
    id.get(..keep).unwrap_or(id)
}
```

`Notice` (report.rs): `#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)] pub enum Notice { #[default] Plain, Warn, Quiet }` — "How a row's reason reaches a human (M4b-3): `Plain` in the row; `Warn` in the row and as a stderr warning; `Quiet` JSON only, and a `-v` note". `render_human`: `let status = match (&r.reason, r.notice) { (Some(reason), n) if n != Notice::Quiet => format!("{} ({})", r.status, escape(reason)), _ => r.status.to_string() };`.

F.2 Images:

```rust
// image_ref.rs
/// `{host}/{api_repo}:{effective_tag}`, Docker Hub hosts as `docker.io`
/// (moved-tag rules match it, D81): `alpine` → `docker.io/library/alpine:latest`.
pub fn canonical(&self) -> String {
    let host = if self.is_docker_hub() { "docker.io" } else { self.host_str() };
    format!("{host}/{}:{}", self.api_repo(), self.effective_tag())
}

// decide.rs, decide_image, right after the `Current` check:
if let Some(old) = r.digest.as_deref() {
    let full = r.canonical();
    let m = Move { family: MoveFamily::Image, class: MoveClass::of(r.tag.as_deref()),
                   full_ref: &full, version: r.effective_tag(), old, new: &digest };
    return match ctx.moved.verdict(&m) {
        Verdict::Block(reason) => Err(reason),
        Verdict::Repin { reason, notice } => Ok(ImageDecision::Repin { digest, reason, notice }),
    };
}
// ImageDecision gains: Repin { digest: String, reason: String, notice: Notice }
// pin_inline_image: Ok(ImageDecision::Repin { digest, reason, notice }) => {
//     f.reason = Some(reason); f.notice = notice;
//     (Status::Pinned, Some(splice_value(token, &r, &digest))) }
```

The final `Ok(ImageDecision::Pin { digest })` is then reached only for unpinned refs (the update branch already requires `r.digest.is_none()`).

F.3 policy.rs (as built after T16):

```rust
enum RefDecision {
    Current,
    Pin { sha: String, note: Option<(String, Notice)> },
    Update { version: String, sha: String, note: Option<(String, Notice)> },
    Skip(String),
}

/// Q3 (D85): a comment-derived version that does not exist names the comment.
fn comment_hint(e: String, cur: &Current<'_>) -> String {
    if cur.pinned.is_some() && e.ends_with(pin_core::git::REF_NOT_FOUND) {
        format!("{e} — the comment \"# {}\" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line", cur.version)
    } else { e }
}

async fn decide_ref(ctx: &Ctx, update: &UpdatePolicy, moved: &MovedPolicy, host: Option<&str>,
                    project: &str, full: &str, cur: &Current<'_>) -> Result<RefDecision, String> {
    // step 1 (T6, T8)
    let sha = ctx.gitlab_resolve(host, project, cur.version).await.map_err(|e| comment_hint(e, cur))?;
    let full_ref = format!("{full}@{}", cur.version);
    let mv = cur.pinned.filter(|p| *p != sha).map(|old| Move {
        family: MoveFamily::Git, class: MoveClass::of(Some(cur.version)),
        full_ref: &full_ref, version: cur.version, old, new: &sha });
    if update.enabled && docker::parse(cur.version).is_some() {
        let tags = ctx.gitlab_tags(host, project).await.map_err(|e| format!("tag list: {e}"))?;
        let mut dated: Vec<(String, Option<i64>)> =
            tags.iter().map(|t| (t.name.clone(), t.created_unix)).collect();
        // step 4 (T16, D83/D84)
        if needs_dates(cur.version, &dated, update) {
            if update.releases {
                let rel = ctx.gitlab_releases(host, project).await.map_err(|e| format!("releases: {e}"))?;
                fill_dates(&mut dated, |n| rel.get(n).copied());
            }
            if update.undated == Undated::CommitDate {
                fill_dates(&mut dated, |n| tags.iter().find(|t| t.name == n).and_then(|t| t.committed_unix));
            }
        }
        let label = host.unwrap_or(ctx.gitlab_primary());
        match pick_dated(cur.version, &dated, update, ctx.now_unix, label) {
            Pick::To(version) => {                                    // step 3 (T7)
                let sha = /* as M4b-2: the picked tag's commit from `tags`, an error if missing */;
                let note = mv.as_ref().map(|m| moved.bumped(m, &version));
                return Ok(RefDecision::Update { version, sha, note });
            }
            Pick::Blocked(r) if mv.is_none() => return Ok(RefDecision::Skip(r)),
            Pick::Blocked(_) | Pick::Keep => {}
        }
    }
    // step 2 (T6)
    Ok(match mv {
        None if cur.pinned == Some(sha.as_str()) => RefDecision::Current,
        None => RefDecision::Pin { sha, note: None },
        Some(m) => match moved.verdict(&m) {
            Verdict::Block(r) => return Err(r),
            Verdict::Repin { reason, notice } => RefDecision::Pin { sha: m.new.to_string(), note: Some((reason, notice)) },
        },
    })
}
```

(`Move` borrows `sha` and `full_ref`; in the last arm the SHA is taken from `m.new`, or clone `sha` before building `mv` — whatever the borrow checker accepts.) `written(f, src, t, &cur, new_value, status, version, note)`: after the existing body, `if let Some((r, n)) = note { f.reason = Some(r); f.notice = n; }`. Call sites: `resolve_component` passes `full = format!("{}/{}/{}", parts.host, parts.project, parts.name)`, `resolve_include` passes `format!("{}/{project}", ctx.gitlab_primary())`; both pass `&ctx.moved`.

F.4 gitlab.rs:

```rust
/// Every page of a paged list (M4b-2 loop, shared by M4b-3): `url(n)` from
/// the base only (D71); `x-next-page` absent/empty → done, not an integer
/// > n → malformed, > MAX_TAG_PAGES → `more than {MAX_TAG_PAGES * 100} {noun}`.
/// `Ok(None)` = 404 on page 1; a 404 later → `gitlab api: {list} page {n} not found`.
async fn get_all_pages(&self, url: impl Fn(u32) -> String, list: &str, noun: &str)
    -> Result<Option<Vec<String>>, GitLabError>;
// tags: get_all_pages(|n| format!("{}/projects/{}/repository/tags?order_by=version&sort=desc&per_page=100&page={n}", …), "tag list", "tags")
//       None → Unresolved("{project} not found"); each body → parse_tags.

/// Release dates of `project` (M4b-3, D83):
/// `GET {base}/projects/{id}/releases?order_by=created_at&sort=desc&per_page=100&page={n}`
/// via `get_all_pages(…, "release list", "releases")`; `None` (404 on page 1) → empty.
/// Per item: `tag_name` (a string, else malformed) → max(`created_at`, `released_at`)
/// over the parseable ones (`ver::age::parse_rfc3339_unix`); neither → no entry.
/// Every other field is ignored and nothing in a body is ever requested.
pub async fn releases(&self, project: &str) -> Result<BTreeMap<String, i64>, GitLabError>;
```

`dot_segment(project)` → empty map without a request. `Ctx::gitlab_releases` mirrors `gitlab_tags` (memo `gitlab_releases`, `not_trusted` mapping).

F.5 run.rs / ver/age.rs:

```rust
/// `release_age.undated` (M4b-3, D84): a tag still undated after the Releases API.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Undated { #[default] Unknown, CommitDate }
// UpdatePolicy gains `pub releases: bool` (ask the Releases API; default true) and `pub undated: Undated`;
// impl Default for UpdatePolicy { enabled: false, allow_major: false, min_age_days: 0,
//     unknown_age: AgePolicy::Allow, releases: true, undated: Undated::Unknown }

/// Some update candidate of `cur` has no date and the guard is on (M4b-3):
/// only then is a second date source asked.
pub fn needs_dates(cur: &str, tags: &[(String, Option<i64>)], u: &UpdatePolicy) -> bool {
    if u.min_age_days == 0 { return false; }
    let undated: Vec<String> = tags.iter().filter(|t| t.1.is_none()).map(|t| t.0.clone()).collect();
    crate::ver::docker::pick_latest_stable(cur, &undated, u.allow_major).is_some_and(|c| c != cur)
}

/// Unknown dates from `date`; known dates are kept.
pub fn fill_dates(tags: &mut [(String, Option<i64>)], date: impl Fn(&str) -> Option<i64>) {
    for t in tags.iter_mut().filter(|t| t.1.is_none()) { t.1 = date(&t.0); }
}
```

F.6 Toolkit config (repo.rs):

```rust
// RepoFile gains `moved_tags: Option<MovedTagsTable>`; ReleaseAgeTable gains
// `releases: Option<bool>`, `undated: Option<UndatedValue>`.
#[derive(Deserialize)] #[serde(deny_unknown_fields)]
struct MovedTagsTable { git_exact: Option<ActionValue>, image_exact: Option<ActionValue>,
                        floating: Option<ActionValue>, rules: Option<Vec<RuleTable>> }
#[derive(Deserialize)] #[serde(deny_unknown_fields)]
struct RuleTable { #[serde(rename = "match")] pattern: String, action: ActionValue }
#[derive(Deserialize)] #[serde(rename_all = "lowercase")]
enum ActionValue { Block, Warn, Quiet }
#[derive(Deserialize)] #[serde(rename_all = "kebab-case")]
enum UndatedValue { Unknown, CommitDate }
// after mapping: MovedPolicy::compile(MovedSpec { rules: <these>, ..Default::default() })
//     .map_err(|e| fatal(format!("moved_tags.{e}")))?;
```

Layer gains `moved_git_exact`, `moved_image_exact`, `moved_floating: Option<MoveAction>`, `moved_rules: Option<Vec<RuleSpec>>` (replace), `accept_moved: Option<bool>`, `releases: Option<bool>`, `undated: Option<Undated>`, `verbosity: Option<Verbosity>` (`enum Verbosity { Default, Verbose }` in config/mod.rs). `Effective` gains `moved: MovedSpec`, `verbose: bool`. Fold: `let (d, u) = (MovedSpec::default(), UpdatePolicy::default());`, every new field `acc.x.unwrap_or(d.x)` / `unwrap_or(u.x)`; `verbose: acc.verbosity == Some(Verbosity::Verbose)`.

F.7 `config show` new lines (defaults): `release-age.releases = true`, `release-age.undated = unknown`, `moved-tags.git-exact = block`, `moved-tags.image-exact = warn`, `moved-tags.floating = quiet`, `moved-tags.rules = []`, `moved-tags.accept = false`, and after `json = …`: `verbosity = default`. `rules` = a `toml::Value::Array` of tables `{action, match}` rendered by `to_string()` (keys sorted: `[{ action = "warn", match = "^docker\\.io/library/" }]`).

F.8 lib.rs, after `finish_report` (replacing `out.stderr.push_str(&error_lines(&report));`):

```rust
let (notes, warnings) = moved_lines(&report, eff.verbose);
out.stderr.push_str(&notes);
out.stderr.push_str(&error_lines(&report));
out.stderr.push_str(&warnings);

/// Moved-tag notices (D81): `-v` notes for quiet re-pins, warnings for
/// warn re-pins, `pin-toolkit: {note|warning}: {file}:{line}: {reason}`,
/// escaped, in report order. Stdout is never affected.
fn moved_lines(report: &Report, verbose: bool) -> (String, String)
```

### G. Test data

G.1 `class_of_table`: Exact: `1.2.3`, `v1.2.3`, `1.2.3-alpine`, `1.2.3rc1`, `1.2.3.4`, `v10.0.0-x`, `20.04.1`. Floating: `1`, `1.2`, `3.20`, `v1`, `24.04`, `latest`, `stable`, `main`, `feature/x`, `""`, `None`, `abc1234` (commit-hash rule), `20240101`. `short_id_table`: `sha256:` + 64×`0` → `sha256:000000000000`; `e3262fdd0914fa823210cdb79a8c421e2cef79d8` → `e3262fdd0914`; `abc` → `abc`; `sha256:ab` → `sha256:ab`.

G.2 `verdict_texts` (git, `1.1.0`, old SHA0, new `a49a65de7a437b6bf1207149647dde9db03b9fb9`): default (block) `tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43 — possible supply-chain attack; verify it, then re-run with --accept-moved`; `git_exact = Warn` → `tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43; re-pinned (moved_tags.git_exact = warn)`; accept → `…; re-pinned (--accept-moved)`; rule 0 quiet → `…; re-pinned (moved_tags.rules[0])`; image exact default (`3.20.1`) → `…; re-pinned (moved_tags.image_exact = warn)`; image floating default (`3.20`, `sha256:0…`, `sha256:988c95f237…`) → `tag moved: 3.20 was sha256:000000000000, now sha256:988c95f23779; re-pinned (moved_tags.floating = quiet)`; `bumped(.., "1.2.0")` → `tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43; updated to 1.2.0`.

G.3 `canonical_table`: `alpine` → `docker.io/library/alpine:latest`; `alpine:3.20@sha256:…` → `docker.io/library/alpine:3.20`; `docker.io/x/y:1` → `docker.io/x/y:1`; `index.docker.io/library/alpine:3` → `docker.io/library/alpine:3`; `ghcr.io/o/i:v1` → `ghcr.io/o/i:v1`; `reg:5000/a/b` → `reg:5000/a/b:latest`.

G.4 T11 wiremock: page 1 `x-next-page: 2` items `{tag_name: "1.0.0", created_at: "2020-01-01T00:00:00Z", released_at: "2019-01-01T00:00:00Z"}` (→ 2020), `{tag_name: "1.1.0", created_at: "2026-11-19T00:00:00Z", released_at: "2010-01-01T00:00:00Z", historical_release: true}` (backdated → 2026-11-19), `{tag_name: "1.2.0", created_at: "2026-01-01T00:00:00Z", released_at: "2999-01-01T00:00:00Z", upcoming_release: true}` (→ 2999); page 2 `x-next-page: 3` `{tag_name: "1.3.0", released_at: "2020-01-01T00:00:00Z"}` (created missing → 2020), `{tag_name: "1.4.0", created_at: "x"}` (no entry); page 3 `x-next-page: ""`, `[]`. URL plant: every item carries `_links: {self: "<B>/r"}`, `assets: {links: [{url: "<B>/a"}], sources: [{url: "<B>/s"}]}`, `evidences: [{filepath: "<B>/e"}]`; page 1 a `Link: <B>/p2; rel="next"` header; B mounts a catch-all `.expect(0)`.

G.5 FakeGitLab `g%2Frel` (TAG_OLD, TAG_YOUNG as today; NOW = `age_now()`, d = 14):

| tag | created_at | commit.committed_date | release (created_at, released_at) | date by release | date by commit |
|---|---|---|---|---|---|
| 1.0.0 | OLD | OLD | — | OLD (tag) | OLD (tag) |
| 1.1.0 | null | OLD | (OLD, OLD) | OLD | OLD |
| 1.2.0 | null | OLD | (YOUNG, OLD) backdated | YOUNG | OLD |
| 1.3.0 | null | YOUNG | — | unknown | YOUNG |
| 1.4.0 | null | YOUNG | — | unknown | YOUNG |

Literal rows (cur 1.0.0): releases on + unknown + Block → 1.1.0; off + commit-date + Block → 1.2.0; on + commit-date + Block → 1.1.0; on + unknown + Allow → 1.4.0; off + unknown + Block → `skipped (release age unknown (gitlab.com; release_age.unknown = block))`; d = 0 → 1.4.0 with no `/releases` request. `g%2Fbrokenrel`: tags `1.0.0 OLD`, `1.1.0 null`; releases → 500. Every other project: releases `[]`, committed_date = TAG_OLD.

G.6 `moved_tags.rs` file (Z = 64×`0`; ids from `fake_hex`):

```yaml
exact:
  image: alpine:3.20.1@sha256:{Z}
floating:
  image: alpine:3.20@sha256:{Z}
untagged:
  image: alpine@sha256:{Z}
component: gitlab.com/g/p/c@{SHA0}  # 1.1.0
include:
  - project: g/p
    ref: {SHA0}  # main
```

Moved set = lines 2, 4, 6, 7, 10. Defaults: line 2 warn, 4/6/10 quiet, 7 block. Expected new ids: `fake_hex("library/alpine:3.20.1", 64)`, `…:3.20`, `…:latest` (as FakeRegistry keys them), `S(g%2Fp, main)`.

### H. Docs

H.1 README places: Options table (`--accept-moved`; `-v, --verbose`); `### .pin-toolkit.toml` (`[moved_tags]` with the three keys and a `rules` example; `[release_age] releases = true`, `undated = "unknown"`); `### config show` (example lines incl. the block near README line 631); `### Environment` (`PIN_TOOLKIT_MOVED_GIT_EXACT`, `PIN_TOOLKIT_MOVED_IMAGE_EXACT`, `PIN_TOOLKIT_MOVED_FLOATING`, `PIN_TOOLKIT_RELEASE_AGE_RELEASES`, `PIN_TOOLKIT_RELEASE_AGE_UNDATED`, `PIN_TOOLKIT_VERBOSITY`); `### Report` (`reason` on pinned/updated rows; the `tag moved: ` marker); `### Exit codes` (a blocked move is `unresolved` → 1); `### Tag updates (--update)` (the "already pinned" bullet links Moved tags); `### Release age guard` (Releases API, the max-date rule and why, `undated`, the `releases:` error, `releases = false`); new `### Moved tags`; `### Components & includes` "Re-pin and `--check`" (exact git tags block by default, branches/`v1` refresh quietly; the Q3 text replaces "`unresolved (… not found …)`"); "Behaviour changes (M4b-3)": silent image re-pins now warn (exact) or note (floating, JSON); moved exact git tags block; pinned rows may carry a reason.

H.2 Spec rows (exact; append after D78):

`| D80 | M4b-3 moved-tag guard (owner Q1, rounds 2–3). A pinned reference (image `…@sha256:`, or a component/include SHA with a version comment, D75) whose version now resolves to another id has moved. Class: `exact` = `ver::docker::parse` gives ≥ 3 numeric release parts (`1.2.3`, `v1.2.3`, `1.2.3-alpine`), else `floating` (`3.20`, `v1`, `latest`, no tag, branches). Action: `block` → `unresolved (tag moved: …)`, nothing written, exit 1; `warn` → re-pinned, `pinned` row with the reason and a stderr warning; `quiet` → re-pinned, `pinned` row whose reason is in JSON only and a `-v` note. Defaults, one constant each in `pin_core::moved`: git exact `block`, image exact `warn`, floating `quiet`. Reason `tag moved: {version} was {old}, now {new}` (ids: 12 hex, `sha256:` kept) + ` — possible supply-chain attack; verify it, then re-run with --accept-moved` / `; re-pinned ({source})` / `; updated to {tag}`; the prefix `tag moved: ` is the machine-readable marker (no new JSON key; `reason` may appear on `pinned`/`updated` rows) | owner, main, planner (M4b-3 plan) | moved git version tags are the tj-actions/changed-files attack (2025); Docker rebuilds even exact tags (Renovate: a digest update), so images warn |`

`| D81 | Moved-tag settings: `[moved_tags] git_exact, image_exact, floating` = `block`/`warn`/`quiet`; `rules = [{ match = '<regex>', action = "…" }]`, ordered, unanchored regex search over the full reference (images `{host or docker.io}/{api repo}:{tag}`, components `{host}/{project}/{name}@{version}`, includes `{primary}/{project}@{ref}`), the first match beats the class setting; `--accept-moved` turns `block` into `warn` for one run (no env twin). Env `PIN_TOOLKIT_MOVED_{GIT_EXACT,IMAGE_EXACT,FLOATING}`. Repo, env and CLI layers (not global); `rules` replace across layers; an invalid regex is exit 2 (``{file}: moved_tags.rules[i].match: invalid regex `p` ``). `-v`/`--verbose` and `PIN_TOOLKIT_VERBOSITY=default/verbose` (the projects-policy design's names) show quiet moves as `pin-toolkit: note: {file}:{line}: {reason}`; warnings `pin-toolkit: warning: {file}:{line}: {reason}`; stderr order notes, file errors, warnings; stdout never depends on verbosity. pin-core depends on `regex` | owner (round 2), planner | the owner's setting + allow-list pattern; a per-run force must be deliberate |`

`| D82 | Moved tags and `--update`: bumping a moved component/include to another tag writes that tag's SHA (no re-pin of the moved tag) and reports `tag moved: …; updated to {tag}` with a warning (a note when the action is `quiet`), never blocks; a release-age `Blocked` pick with a moved current applies the moved verdict instead of `skipped (release age …)`. Pinned images are never bumped (unchanged), so the verdict applies | owner C4, planner | the bump leaves the moved tag; a skip would hide the move with exit 0 |`

`| D83 | Release dates for undated GitLab tags (owner Q2, C5): only when `--update` ∧ `min_age_days > 0` ∧ `release_age.releases` (default true) ∧ an update candidate has no `created_at`: `GET /projects/:id/releases?order_by=created_at&sort=desc&per_page=100&page=n`, all pages via `x-next-page` (≤ 100 pages, bodies ≤ 8 MiB, page URLs from the base only, no URL from a release followed), memo `(host, project)` with errors, the same host gate, client and credential as the tag list (D37, D45). Date = max(`created_at`, `released_at`): `released_at` is user-set (backdated historical releases), `created_at` is server-set. 404 on page 1 = no releases; other failures `unresolved (releases: …)` | owner, planner (M4b-3 plan; the list rather than one request per tag) | bounded requests per project; the reviewed paging of D76/D78 |`

`| D84 | Still-undated tags: `release_age.undated = "unknown"` (default: `release_age.unknown` decides) or `"commit-date"` (the tag list's `commit.committed_date`, no extra request; author-controlled, hence opt-in). Precedence: tag `created_at` → release date (D83) → commit date → `release_age.unknown`. Env `PIN_TOOLKIT_RELEASE_AGE_RELEASES`, `PIN_TOOLKIT_RELEASE_AGE_UNDATED` | owner Q2, C5 | the commit date can make a fresh tag look old |`

`| D85 | Q3: a pinned SHA's one-word comment that names no tag or branch fails as before, with the reason extended: `{client text} — the comment "# {v}" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line` (only for not-found; `git::REF_NOT_FOUND` is the one source of the client's text) | owner Q3 | loud and self-explaining |`

§6.10 "Moved references (M4b-3)": the behaviour table of §D, the class rule, the defaults, rules/accept, the transport (`Notice`), references D80–D82. §10 row: `| M4b-3 | done (branch `m4b3`, commits `M4b3.T1`…`M4b3.T26`; D80–D85): moved-tag guard (exact/floating, block/warn/quiet, rules, `--accept-moved`, `-v`), GitLab Releases API dates and `release_age.undated`, Q3 text | M | yes |`; D34 order: `M4b-2 ✓ → M4b-3 ✓ → M7 …`.

### I. Interactions with the variable-resolution (V) and projects-policy (P) designs (worktree `vars`) — for sequencing, not planned here

- P §10 verbosity: M4b-3 builds `-v`/`--verbose` and `PIN_TOOLKIT_VERBOSITY` with two levels; P adds `quiet`, the global key, `pin_core::diag` and the summary block. M4b-3's warning/note lines already use P's text forms (`pin-toolkit: warning: {file}:{line}: …`), so P's `Diagnostics` can absorb `moved_lines` without text changes; P's JSON `warnings` array will then also carry the warn moves.
- P §8 `[pin]` migration table: add `[moved_tags] git_exact/image_exact/floating/rules` → `[pin] moved-git-exact`, `moved-image-exact`, `moved-floating` and rules → `[[pin.rules]]` with a `moved = …` setting (or keep `[moved_tags]`); `[release_age] releases/undated` → `[pin] release-dates`, `undated`. Flag to the designs' owner.
- P M-O `reason_class`: block rows → class `policy` (or a new `moved`); warn/quiet rows are not skipped (no class).
- P M-C `Decision`: `decide_ref`'s `&MovedPolicy` parameter is the seam, as `&UpdatePolicy` was.

### Planted violations (tick in the commit body when the red was seen)

- [x] T1 a/b/c · [x] T2 a/b/c · [x] T3 a/b · [x] T4 a/b · [x] T5 a/b/c · [x] T6 a/b/c · [x] T7 a/b · [x] T8 a/b · [x] T9 · [x] T10 · [x] T11 a/b/c · [x] T12 a/b · [x] T14 a/b · [x] T15 · [x] T16 a/b/c · [x] T17 a/b · [x] T18 · [x] T19 · [x] T20 · [x] T21 · [x] T22 a/b/c · [x] T23 · [x] T24 (live) · [x] T25

### J. Coverage gap (run by a human)

- gitlab.com: real release lists (paging, the 404 when releases are hidden, the job token's access to `/releases` — documented in GitLab's Releases API "Authentication", proven only by wiremock), the size of real release pages — T24 opt-in.
- Real registries: how often exact image tags move (Docker official images rebuild) — the warning volume is a UX question, not testable offline.
- The CI smoke and dogfood jobs run the released image: M4b-3 is exercised there only after a release.
- `-v` together with the policy design's future levels (not built yet).

### K. Security review checklist (T13)

D37 (job token only to `CI_SERVER_HOST`), D45 (unbound host → the not-trusted text, no token sent), D71 (same-origin redirects, page URLs from the base; no URL from `_links`/`assets`/`evidences`/headers), D78 (≤ 100 pages, ≤ 8 MiB, error texts), release fields used only as map keys and dates (a `tag_name` never reaches a URL, a file or a terminal unescaped), the date rule (backdating), the 404-as-empty decision (an attacker-controlled 404 can only make dates unknown, which `release_age.unknown` governs), memo key `(host, project)`, no token in debug lines (D66) for the new endpoint. Also judge (not in scope to change): an annotated tag's `created_at` is the tagger date (client-set) — a §14.1 carry-over if confirmed.

### Risks

1. Image exact = warn: Docker rebuilds make warnings routine (by design; rules can quiet them).
2. Git exact = block can stop a project that legitimately re-tags; users need a rule or `--accept-moved` (documented).
3. Release pages near 8 MiB (very long release notes) → `unresolved (releases: gitlab api: response larger than 8 MiB)`; escape hatch `release_age.releases = false`.
4. `reason` on `pinned`/`updated` rows is new for JSON consumers; the human row of a quiet move shows no reason (a `--check` failure from a branch move is explained only by JSON or `-v`).
5. T22 adds stderr lines to runs with warn moves (CI logs); `--json` consumers read stdout only.
6. Q3 detection relies on the suffix constant; a future client text change must keep `REF_NOT_FOUND` (unit test pins it).
7. Policy-design overlap (verbosity, warnings, config shape): designed to be absorbed (§I), but P's merge will touch the same lines in lib.rs/show.rs.

### Open questions (planner)

1. (main) Security review of T9–T12 before T14 (T13, Opus review card) — confirm.
2. (main) Forward §I to the variable/policy designs' owner (verbosity subset, `[pin]` migration rows, `reason_class` for blocked rows).

### Open for main (calls that refine or deviate from the brief; recommendation given)

1. Config shape: `[moved_tags] git_exact | image_exact | floating = "block"|"warn"|"quiet"`, `rules = [{ match = '…', action = "…" }]`; env `PIN_TOOLKIT_MOVED_GIT_EXACT/IMAGE_EXACT/FLOATING`; `config show` `moved-tags.*`. Snake-case section and keys follow `[release_age] min_days`. Not `[pin] moved-tags` (C2's sketch): `[pin]` is the projects-policy design's future section with its own rules model; introducing it now with one key would pre-empt that design. Recommendation: as planned; add the mapping to P's migration table.
2. Class rule for git: `exact` needs ≥ 3 numeric parts for git as for images, so `v1`/`v1.2` git tags are floating (quiet). Round 2 says "git version tags" are exact; read literally, `v1` would block. Recommendation: as planned (GitHub-Action-style major tags move by design).
3. Release date = max(`created_at`, `released_at`), not `released_at` (owner's word): `released_at` is user-settable and backdatable ("historical release"), which defeats the guard. Recommendation: as planned; tell the owner.
4. Releases endpoint: the list (≤ 100 requests per project, one memo, the reviewed paging) instead of `/releases/:tag_name` (one request per undated candidate, unbounded under `block`).
5. C4 refinement (D82; the "never blocks" half superseded by final review M1, see Amendments after the final review): a bump away from a moved tag never blocks (warning, or a note if quiet); release-age `Blocked` + moved → the moved verdict (behaviour change vs M4b-2, where it was `skipped`).
6. No env twin for `--accept-moved` (a footgun as a CI variable). If wanted: `PIN_TOOLKIT_ACCEPT_MOVED` boolean, 5 lines in T18.
7. Quiet transport: human row without reason, JSON reason, `-v` stderr note (P's note channel). The alternative "show the reason in the row with `-v`" makes stdout depend on verbosity (P forbids it).
8. Warn = one stderr warning per site at the end of the run; no summary block (P §10.6 builds it later).
9. JSON: no structured key; the `tag moved: ` prefix is the marker. A key (`moved: {version, old, new}`) would be additive but touches 17 literal sites and overlaps P's `reason_class`; defer to P.
10. Release list 404 (page 1) = no release dates; every other error is `unresolved (releases: …)`, escape hatch `release_age.releases = false`.
11. `regex` as a pin-core dependency (gate VIOLATION row): already in Cargo.lock; the alternative is `ignore`-style wildcards (the owner asked for regex).
12. Q3 hint only for not-found errors of comment-derived versions.
13. Write path: my write permission covers only `/home/pallon/projects/pin-ci-images/docs/plans/m4b3-moved-tag-guard.md` (the main checkout), not the m4b3 worktree, so the plan sits there untracked and is NOT yet committed on m4b3. Needed: permission to move it into the worktree and commit it (`git -c commit.gpgsign=false commit` on m4b3), or main does that.
