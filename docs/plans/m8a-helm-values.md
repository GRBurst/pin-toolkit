# Plan: m8a-helm-values
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->
Request: Implement milestone M8a of docs/superpowers/specs/2026-11-09-pin-toolkit-design.md (§4 rows H2, H3 and the "M8 note" under them; O2; §5.1; §6.1 crate layout; §6.2 plugin model and routing D39; §6.9 template masking and its limits; §10 row M8a; §14.1 items "Before M8", L3 "never splice at an empty span", L3 masking limits, the M7/M6 carry-overs; K as built: `pin_core::keys` registry and its drift tests): a new `helm` plugin (crate `crates/pin-helm`, cargo feature `helm`, on by default) with one kind, `values-image`, that pins container images in Helm values files — `*image: "repo:tag[@sha256:…]"` strings (H2, "same as C1") and `image: {registry?, repository, tag|version, digest?}` maps (H3): an existing `digest:` key is filled and the tag kept; without one the digest is appended to the tag (`tag: "1.2.3@sha256:<d>"`, O2) unless the re-added repo key `plugins.helm.values.tag-digest = false` (→ `skipped (no digest key)`). Values files are scanned with `{{ }}` masking; templated values are `skipped (templated)`. Images resolve through the existing OCI path (`decide_image`/`pin_inline_image`: update, release age, moved tags), no new credential source. READ the "Design notes" section at the end of this file FIRST (decisions D132–D151, behaviour table §D, scenario map §E, snippets §F, planted violations, Open for main §L). Base: branch m8a starts at the M7 tip (M7 and K are complete, maybe not yet on main; the branch may be rebased). `BASE` below = `$(git rev-list -1 --grep='^M7.T28:' HEAD)` (the M7 close-out commit, stable across rebases; record its hash in the T1 commit body). One milestone, strictly sequential tasks.
Invariants:
  - Cargo env for every check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH`. T17, T18 and T22 run `bash scripts/gate.sh`; T18 runs `bash scripts/nix-check.sh`. One commit per task: `git -c commit.gpgsign=false commit`, message `M8a.Tn: <summary>`
  - RED first: a new symbol is first added as a stub (`todo!()`-free: `vec![]`/`None`/`false`/`Ok(vec![])`/a `Skipped` finding with reason `"todo"`) so the new tests compile and fail on an assertion. A test marked "guard (green at RED)" pins behaviour an earlier task (or the existing code) already has: its planted violation is its red. Commit body: "red seen: <test>: <failure>" and "planted: <what> -> red seen"
  - Existing tests stay unchanged except (each named again in its task, with the reason): T1 (the "known, not built" witness moves from `helm` to `github-actions`: pin-toolkit tests/cli.rs `plugins_notes_an_unbuilt_only_plugin` and the full `config show` test that writes `[plugins.helm]\nrun = false` (≈ l.215–275); tests/config_layers.rs `only_and_subcommand_rules` (the helm rows) and `not_built_plugin_in_config_is_a_notice`; tests/exit_codes.rs rows 11/12; tests/aliases.rs `pin_helm_alias_not_in_build` (renamed `pin_github_actions_alias_not_in_build`); src/show.rs `plugins_unbuilt_lists_set_keys_only`); T6 (`Selection` gains a field: the struct literals in pin-core tests/run_pin_file.rs (3) and pin-gitlab-ci tests/plugin.rs (3) add `tag_digest: true`); T15 (pin-core keys.rs test list `FILE_KEYS`; pin-toolkit config/mod.rs merge-rule table test (the `("plugins.helm.aliases.<name>", Replace)` table); config/repo.rs the D120 rows `values = { tag-digest = true }` → unknown field, which now parses); T16 (tests/cli.rs `plugins_lists_compiled_and_known` and the full `config show` test gain the helm lines; tests/run.rs the JSON keyset test `run-json-empty` (`{"gitlab-ci": zero}` → `{"gitlab-ci": zero, "helm": zero}`, and `{}` → `{"helm": zero}` with gitlab-ci off); src/show.rs tests that list every built plugin's defaults, if any). Any other existing test that turns red is a stop-and-report. Parse-only CLI unit tests that name `helm` (cli.rs `--only gitlab-ci,helm`, `parsed(&["helm"])`, `--kind helm:…`, `pin-helm` dispatch) never consult the build and stay unchanged
  - Insta snapshots: NO existing snapshot changes (the toolkit fixture snapshots run `pin-toolkit gitlab-ci …`, so the helm plugin never joins them). New snapshots only in T14 (pin-helm fixtures) and T17 (toolkit human/json for two helm fixtures). Check (SNAPCHECK): `test -z "$(git diff --name-only --diff-filter=MD "$BASE" -- '*.snap')"` and `test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"`; every task after T14 also runs `INSTA_UPDATE=no cargo test -p pin-helm --test fixture_snapshots`, after T17 also `INSTA_UPDATE=no cargo test -p pin-toolkit --all-features --test helm_values`
  - No git-tracked file matches the helm default globs (the repo's own dogfood run must not pick up test fixtures): `test -z "$(git ls-files | grep -E '(^|/)values([-.][^/]*)?\.ya?ml$')"` holds after every task. pin-helm fixtures are named `crates/pin-helm/tests/fixtures/{strings,maps,multidoc,crlf,templated,update}.yaml`; e2e tests write values files only inside scratch repos
  - JSON schema v1, `Status` values, the exit-code table and every existing reason text stay unchanged. New reason texts: exactly those of §D (each pinned by a test). Messages that name a config key use `pin_core::keys::name::*` and never echo a value (K D125)
  - New crate `crates/pin-helm` (spec §6.1) with workspace-only dependencies (pin-core features `oci`, `yaml`; dev: pin-core `test-support`, tokio, wiremock, insta, serde_json, globset); no new external dependency; Cargo.lock changes only by the new workspace member (`cargo metadata --offline` updates it). `decide_image`, `pin_inline_image`, `splice_value`, `splice_update`, `ImageRef` are untouched: `git diff --quiet "$BASE" -- crates/pin-core/src/oci/decide.rs crates/pin-core/src/oci/splice.rs crates/pin-core/src/oci/image_ref.rs crates/pin-core/src/oci/creds.rs crates/pin-core/src/net.rs crates/pin-core/src/net` after every task
  - D38: pin-helm resolves only through `pin_core::oci::{decide_image, pin_inline_image}` (which use `Ctx`); no `RegistryClient`, `reqwest` or `std::env` in crates/pin-helm/src (`! grep -rnE 'RegistryClient|reqwest|std::env' crates/pin-helm/src`). gate.sh and nix d38 include pin-helm from T7/T18. Credentials: the existing per-host OCI chain (D37/D45/D67/D71) — no new credential source; no secret in any output
  - Byte-exact edits: an H2 finding has at most one splice (the value token); an H3 finding at most two (the tag-field token, the digest token or one insertion after the `digest:` colon). Never a comment, never any other byte; never a splice at an empty span except the `insert_at` insertion (D140). Written values pass the charset guard (D148)
  - Tests write only under target/ or the existing scratch helpers (`repo()`, `scratch_copy`, `tmp_dir`); pin-helm tests copy fixtures under `env!("CARGO_TARGET_TMPDIR")`. No real sleeps; no network except the opt-in live test (`PIN_CI_LIVE=1`). ci/smoke stays unchanged
  - README changes only in T20 — except the one Settings-reference row of T15 (the `readme_key_table_matches_registry` drift test needs it in the same commit). The spec only in T22 (last). Existing README anchors stay (scripts/check-readme-anchors.sh). Production diff ≈ 560 lines; no task > 50 production lines

## M8a: helm plugin skeleton + values-file images (H2 strings, H3 maps, O2 tag-digest), template masking fixes, per-finding splice validation (≈ 560 production lines, ≈ 1900 test lines; 22 tasks). (branch: milestone; depends: —)
Acceptance: every row of the behaviour table (Design notes §D) is executed by the check named in the scenario map (§E); a default all-plugins run walks `**/values.yaml`, `**/values.yml`, `**/values[-.]*.yaml`, `**/values[-.]*.yml` with the `helm` plugin and pins H2 strings like C1 (tag required) and H3 maps per O2, byte-exact and idempotent (re-scan decodes every edited scalar to the expected value, every other scalar unchanged); `--check` exits 1 on an unpinned values image, `--update`, release age and moved tags behave as for C1 images; templated, block, multi-line, aliased, tagless and `sha`/`imageDigest` maps are `skipped` with the §D texts and send no request; `plugins.helm.values.tag-digest` exists in the registry, repo parser, merge, `config show`, the committed repo schema and the README Settings reference (drift tests green), `false` gives `skipped (no digest key)`; a walked file claimed by gitlab-ci and helm is a per-file error (exit 2), an explicit one exits 2 before the run; multi-plugin human output prints per-plugin summaries; a finding whose own edits are invalid or self-overlapping is `unresolved` instead of panicking; a `{{` in a YAML comment no longer swallows the next lines, an unquoted `key: {{ x }}` is reported `skipped (templated)`; `pin-toolkit plugins` lists `helm: enabled`; nix: `plugins-helm` builds and passes the layout check, plugin order is canonical with two plugins; README and spec as built; gate.sh and nix-check green
- [ ] M8a.T1: REFACTOR (tests only): the "known, not built" witness moves from `helm` to `github-actions` so that building helm (T16) does not invalidate it. Mechanical: in each test named below replace the plugin id `helm` by `github-actions`, `pin-helm` by `pin-github-actions`, kind `values-image` by `action`, and the `[plugins.helm] run = false` table of the full `config show` test by `[plugins.github-actions] run = false` (expected line `plugins.github-actions.run = false`); `plugins_unbuilt_lists_set_keys_only` keeps its option table shape but under `github-actions` (options `x = { y = true }`, `extra = [1, 2]`; expected lines in the same sorted order). Tests: pin-toolkit tests/cli.rs `plugins_notes_an_unbuilt_only_plugin` and the full `config show` test (≈ l.215–275); tests/config_layers.rs `only_and_subcommand_rules` (rows naming `helm` with `not in this build`) and `not_built_plugin_in_config_is_a_notice`; tests/exit_codes.rs rows 11/12; tests/aliases.rs `pin_helm_alias_not_in_build` → `pin_github_actions_alias_not_in_build`; src/show.rs `plugins_unbuilt_lists_set_keys_only`. Evidence (commit body): `cargo test -p pin-toolkit` and `cargo test -p pin-toolkit --no-default-features` pass before and after with identical pass counts; `git diff --stat "$BASE"` touches only these test files; BASE hash recorded. Planted: expect `plugin helm not in this build` in the moved exit_codes row 11 -> red (the row really checks the text); revert.
  files: crates/pin-toolkit/tests/{cli,config_layers,exit_codes,aliases}.rs, crates/pin-toolkit/src/show.rs (test module only) · forbidden: production code; changing what a test asserts beyond the id swap · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features` · depends: —
- [ ] M8a.T2: pin-core run.rs per-finding splice validation (§14.1 "Before M8", D147): `mark_invalid(findings, text)` runs in `pin_file` after the non-pin edits are cleared and before `mark_overlaps`: a finding with a splice where `start > end`, `end > text.len()`, or `start`/`end` not on a char boundary → `unresolved (internal: invalid edit)`; two of its OWN splices overlapping by the existing `overlaps` predicate → `unresolved (internal: overlapping edits)`; same field reset as `mark_overlaps` (new None, edits cleared, follow_up None, notice Plain) (§F.1). RED: crates/pin-core/tests/run_pin_file.rs (its fake-plugin pattern; one fake target per finding with given edits): `invalid_edit_bounds_unresolved` (table: `start > end`; `end = len + 1`; offset inside a 2-byte char → each row `Unresolved`, reason `internal: invalid edit`, file bytes unchanged, no panic in release or debug), `self_overlap_unresolved` (edits `0..4` and `2..6` in one finding → `internal: overlapping edits`), `valid_neighbours_still_written` (property: ∀ file with one invalid finding and one valid finding: the written file == `apply(text, valid.edits)`), `two_inserts_same_offset_allowed` (guard (green at RED): one finding, two empty splices at one offset is not an overlap). Planted: (a) check only `start > end` -> invalid_edit_bounds_unresolved red (row `end = len + 1` panics); (b) run `mark_invalid` after `ordered_splices` -> valid_neighbours_still_written red.
  files: crates/pin-core/src/run.rs, crates/pin-core/tests/run_pin_file.rs · forbidden: changing `edit::apply`, `overlaps`, `mark_overlaps` semantics · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features --test run_pin_file && cargo test -p pin-core --all-features --release --test run_pin_file` · depends: M8a.T1
- [ ] M8a.T3: pin-core yaml.rs masking limit 1 (§14.1 L3, D141): a `{{` that lies inside a YAML comment opens no mask. New pure `comment_start(line: &str) -> Option<usize>` (§F.2) and `mask_templates` consults it for the line of each `{{` candidate. RED (yaml.rs unit tests): `comment_start_table` (§G.1 rows), `comment_braces_do_not_mask` (`"# a {{ comment\nimage: {{ .x }}\nb: c\n"` with masking: a scalar at path `b` with value `c` and an `image` node exist; the masked range is exactly the line-2 template), `masked_ranges_skip_comments` (property over the §G.1 generator: ∀ generated text t: ∀ masked range r: `comment_start(line(r.start))` is None or > the column of `r.start`; and the existing `check_mask` property still holds). Guard (green at RED): the existing `masked_scalars_are_templated`, `plain_scalar_next_to_a_mask_is_templated`, `many_tab_separators_and_masking`. Planted: (a) treat any `#` as a comment start (no blank before it) -> comment_start_table red (row `a: b#{{ c }}`); (b) ignore quotes -> comment_start_table red (row `a: "x #{{ y }}"`).
  files: crates/pin-core/src/yaml.rs · forbidden: changing `scan`'s signature or ScanOpts; touching the non-masking path · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --features yaml --lib yaml:: && cargo test -p pin-gitlab-ci` · depends: M8a.T2
- [ ] M8a.T4: pin-core yaml.rs: a masked-empty block value is templated (§6.9 "M8a must report it", D141). In `Walker::templated`, an EMPTY range at a block implicit null (`text[s] == ':'`, not in flow) is templated iff the bytes after `s + 1` on the same line are blanks (space/tab) up to the start of a masked range (§F.3). RED: `masked_empty_value_is_templated` (table: `image: {{ .Values.x }}\n` → `image` scalar value `""`, `templated == true`; `image:   {{ x }} # c\n` → true; `image:\n` → false; `image: # {{ x }}\n` → false (comment, after T3 no mask); `a: {b: {{ x }}}\n` flow → false (documented, flow never), `image: ""\n` → false). Guard (green at RED): `masked_scalars_are_templated`. Add row `image:\nb: {{ x }}\n` → `image` false. Planted: (a) flag every empty span when the file has any mask -> masked_empty_value_is_templated red (that row); (b) let the blank run cross the line break -> same row red.
  files: crates/pin-core/src/yaml.rs · forbidden: changing non-empty-span templating · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --features yaml --lib yaml:: && cargo test -p pin-gitlab-ci` · depends: M8a.T3
- [ ] M8a.T5: pin-core yaml.rs `ScalarRef::insert_at: Option<usize>` (§14.1 L3 "never splice at an empty span", D140): `Some(s + 1)` for a block implicit null whose empty span `s..s` sits on the key's `:` (`text.as_bytes()[s] == b':'`, `!in_flow`); `None` otherwise (every non-empty span, flow nulls, nulls with properties) (§F.4). RED: `insert_at_table` (§G.2 rows), `insert_at_property` (∀ scalar of every §G.2 text and of every pin-gitlab-ci fixture (read via `include_str!` list in the test): `insert_at.is_some()` ⇒ `span.is_empty() ∧ value == "" ∧ text[..at].ends_with(':') ∧ the rest of the line after at is blanks or a comment`; `insert_at.is_none()` for every non-empty span). Planted: (a) `Some(s)` (before the colon) -> insert_at_property red; (b) set it for flow nulls -> insert_at_table red (row `{digest: }`).
  files: crates/pin-core/src/yaml.rs · forbidden: changing `span` semantics (consumers read an empty span as "no value") · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --features yaml --lib yaml:: && cargo test -p pin-gitlab-ci` · depends: M8a.T4
- [ ] M8a.T6: pin-core plugin.rs `Selection::tag_digest: bool` (D143): `From<KindSet>` sets `true` (the O2 default); doc names `plugins.helm.values.tag-digest` via `keys::name` only after T15 (until then plain text). Existing literals add `tag_digest: true`: pin-core tests/run_pin_file.rs (3), pin-gitlab-ci tests/plugin.rs (3) (field added, behaviour unchanged), pin-toolkit enable.rs `selection` (`true` until T16). RED: plugin.rs unit test `selection_from_kinds_defaults_tag_digest_on` (`Selection::from(KindSet::defaults(&[])).tag_digest`). Planted: `From` sets `false` -> red.
  files: crates/pin-core/src/plugin.rs, crates/pin-core/tests/run_pin_file.rs, crates/pin-gitlab-ci/tests/plugin.rs, crates/pin-toolkit/src/enable.rs · forbidden: a `Default` impl for `Selection` (review-1 N1) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features && cargo test -p pin-gitlab-ci && cargo test -p pin-toolkit` · depends: M8a.T5
- [ ] M8a.T7: crate skeleton `crates/pin-helm` (D132–D134): Cargo.toml (§F.5), `src/lib.rs` with `pub const VALUES_IMAGE: &str = "values-image"`, `pub const KINDS: [KindSpec; 1]`, `pub const DEFAULT_FILES: [&str; 4]`, `pub struct Helm` (`PluginMeta` id `"helm"`; `Plugin` with `type Target = ValuesTarget`, `scan` → `Ok(vec![])` stub, `resolve` → skipped `"todo"`), `src/values.rs` with the §F.6 types only; root Cargo.toml `[workspace.dependencies] pin-helm = { path = "crates/pin-helm" }`; Cargo.lock via `cargo metadata --offline --format-version 1 >/dev/null`; scripts/gate.sh D38 step and its `cargo tree` loop include `pin-helm`. RED: crates/pin-helm/src/lib.rs unit tests `meta` (id `helm`; kinds = `[values-image]`, default on; help names H2/H3), `default_files_glob_table` (globset with `literal_separator(true)` as pin-toolkit builds it: match `values.yaml`, `values.yml`, `charts/app/values.yaml`, `deploy/values-prod.yaml`, `values.prod.yml`; no match `Chart.yaml`, `myvalues.yaml`, `values_x.yaml`, `values.yaml.gotmpl`, `values/x.yaml`, `values.json`, `helmfile.yaml`, `templates/deployment.yaml`). Planted: (a) glob `**/values*.yaml` -> default_files_glob_table red (row `values_x.yaml`); (b) kinds default off -> meta red.
  files: crates/pin-helm/{Cargo.toml,src/lib.rs,src/values.rs} (new), Cargo.toml, Cargo.lock, scripts/gate.sh · forbidden: depending on pin-gitlab-ci; pin-core `gitlab` or `test-support` as a normal dependency; Chart.yaml/helmfile globs (M8b/M8c) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test --locked -p pin-helm && cargo clippy --locked -p pin-helm --all-targets -- -D warnings && ! cargo tree --locked -p pin-helm -e normal,build -f '{p} {f}' | grep -q 'pin-core.*test-support'` · depends: M8a.T6
- [ ] M8a.T8: values.rs H2 discovery (pure, D136): `discover(text, tag_digest) -> Result<Vec<ValuesTarget>, ScanError>` scanning with `mask_templates: true`; `is_image_key(k)` (ASCII case-insensitive suffix `image`, byte-based); a non-null scalar whose last path key is an image key and which is not a field of an H3 map → `Inline` or `Skip` per §D rows S1–S20 and the precedence of §F.7; `lib.rs` `scan` = `discover(text, true)` filtered by kind. RED (values.rs unit tests): `string_table` (§G.3 rows: input → `Vec<ValuesTarget>`), `is_image_key_table` (`image`, `Image`, `IMAGE`, `sidecarImage`, `baseimage` yes; `images`, `imageName`, `imagePullPolicy`, `img`, `ïmage`, `` (empty), `ääää` (no, no panic), `äimage` (yes)), `strings_found_at_any_depth` (property over the §G.4 generator: ∀ generated doc set with N image strings at random depths/sequence positions/documents: `discover` yields exactly N targets, in (line, start) order, each `text[start..end]` == the generated token), `parse_error_is_scan_error` (`"a: [\n"` → `Err(ScanError { line: Some(_), .. })`). Planted: (a) `k.ends_with("image")` (case-sensitive) -> is_image_key_table red; (b) `k.len() >= 5 && k[k.len()-5..].eq_ignore_ascii_case("image")` (str slicing) -> is_image_key_table panics on row `ääää` (byte 3 is inside a char); (c) accept tagless strings -> string_table red (row S7); (d) skip sequences -> strings_found_at_any_depth red.
  files: crates/pin-helm/src/{values.rs,lib.rs} · forbidden: network; reading files · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-helm --lib values::` · depends: M8a.T7
- [ ] M8a.T9: values.rs H3 map recognition and reference composition (D137, D138, D144): group scalar/alias/tagged nodes `[.., Key(k), Key(f)]` with `is_image_key(k)` and `f ∈ FIELDS` by `parent` (first of each field wins); a group with a non-empty `repository` is a map candidate; the tag field is `tag` if that key exists, else `version`; `compose(registry, repository, tag, digest)` per §F.8; maps without a digest key and with tag-digest on → `Map { write: Write::Tag }`; with a digest-key token → `Write::DigestKey(DigestSlot::Token)`. Reasons in this task: `templated`, `alias or tag`, `block scalar`, `multi-line scalar`, `no tag`, `unparseable reference` (§F.7 order). RED: `map_table` (§G.5 rows M1–M14, M20–M28 that do not involve the digest-slot reasons), `compose_table` (§G.5 compose rows), `maps_found_property` (property over the §G.4 generator extended with maps: ∀ generated map with field order permuted, block or flow, any depth/document: exactly one target with `line` = the repository line and `reference` = `compose(...)` of the generated fields), `global_image_registry_ignored` (guard (green at RED) once green: a doc with `global: {imageRegistry: mirror.example}` and a map → reference without `mirror.example`). Planted: (a) last-of-each instead of first-of-each -> map_table red (duplicate `tag` row); (b) prefer `version` over `tag` -> map_table red (M12); (c) compose without `/` -> compose_table red; (d) group by path prefix instead of `parent` (two sibling maps in one sequence merge) -> maps_found_property red.
  files: crates/pin-helm/src/values.rs · forbidden: digest-slot reasons (T10); network · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-helm --lib values::` · depends: M8a.T8
- [ ] M8a.T10: values.rs digest slot and the remaining reasons (D140, D142, D146): `DigestSlot::Insert { at }` from `ScalarRef::insert_at`; a digest key that is a flow implicit null → `Skip("empty digest key in flow mapping")`; `sha`/`imageDigest` present → `Skip("unsupported digest key: sha")` / `…: imageDigest`; non-null digest key ∧ `@` in the tag → `Skip("digest in tag and digest key")`; no digest key ∧ no `@` in the tag ∧ `!tag_digest` → `Skip("no digest key")`; null tokens `~`/`null`/`Null`/`NULL`/`""` count as an empty digest (slot kept, reference without digest). RED: `digest_slot_table` (§G.5 rows M4–M7, M15–M18, M20b), `tag_digest_off_table` (same inputs with `tag_digest = false`: only rows without digest key and without a tag digest change, to `no digest key`; property: ∀ §G.5 row: `discover(t, false)` differs from `discover(t, true)` exactly at those rows), `reason_precedence` (one map with several defects per pair of reasons → the earlier §F.7 reason). Planted: (a) treat `digest: ~` as a digest value -> digest_slot_table red (reference `…@~` → unparseable); (b) skip maps with tag digest when `tag_digest = false` -> tag_digest_off_table red (M18 row); (c) swap `no tag` and `unsupported digest key` -> reason_precedence red.
  files: crates/pin-helm/src/values.rs · forbidden: network · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-helm --lib values::` · depends: M8a.T9
- [ ] M8a.T11: lib.rs `Plugin` for H2 and skips: `scan_selected` = `discover(text, sel.tag_digest)` filtered by `sel.kinds`; `ignore_key` (§F.9); `resolve`: `Inline` → `pin_inline_image(ctx, src.text, line, start, end, &value, VALUES_IMAGE)`, `Skip` → a `Skipped` finding (`old` = `reference` = the target's `old`, no edits, no request), `Map` → `resolve_map` stub (skipped `"todo"`). Test harness crates/pin-helm/tests/common/mod.rs (§F.10: wiremock registry, `ctx(update)`, `digest_of(repo, tag)`, `plan(text, sel)` through `DynPlugin::plan`). RED (crates/pin-helm/tests/plugin.rs): `string_pins_like_c1` (S1–S3: status `pinned`, `new` = token with `@digest_of(..)`, quotes kept), `string_current_is_ok` (S4), `string_update` (S6, `--update` policy), `skips_send_no_request` (a file of only §D skip rows: every finding `skipped` with its reason, `registry.received_requests()` empty), `kind_off_scans_nothing`, `ignore_matches_reference` (`ignore = ["nginx:*"]` → no row for `nginx:1.25`, row for `alpine:3.20`; map rows keyed by the composed reference), `tag_digest_reaches_scan` (Selection with `tag_digest: false` → `no digest key`). Planted: (a) resolve a `Skip` through `pin_inline_image` -> skips_send_no_request red; (b) `scan_selected` ignores `sel.tag_digest` -> tag_digest_reaches_scan red.
  files: crates/pin-helm/src/lib.rs, crates/pin-helm/tests/{common/mod.rs,plugin.rs} (new), crates/pin-helm/Cargo.toml (`[[test]]` only if needed) · forbidden: `RegistryClient` outside tests; changing pin-core · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-helm && ! grep -rnE 'RegistryClient|reqwest|std::env' crates/pin-helm/src` · depends: M8a.T10
- [ ] M8a.T12: `src/edit.rs` (new, pure): `map_edit(m: &ImageMap, new_tag: Option<&str>, digest: &str) -> Result<MapEdit, &'static str>` (§F.11: tag write = quoted, Plain → `"…"`; digest token keeps a quote style, null/plain → bare `sha256:<d>`; `Insert { at }` → `Splice::replace(at, at, " " + digest)`; `new_ref` = composed new reference) with the charset guard (D148: tag `^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$`, digest `^sha256:[0-9a-f]{64}$`, else `Err("internal: unsafe edit")`). RED (edit.rs unit tests): `map_edit_table` (§G.6 rows: write × slot × style × update), `map_edit_rescans` (property: ∀ §G.5 map row × digest ∈ {D1} × new_tag ∈ {None, Some("1.27.0")}: `apply(text, edits)` re-scans (`yaml::scan` with masking) without error; the tag field decodes to `new_tag.unwrap_or(base)` [+ `@D1` when `Write::Tag`]; the digest field (if any) decodes to `D1`; every other scalar's (path, value) is unchanged), `guard_rejects_hostile` (`new_tag` `1.0"\n x: y`, `../a`, 129 chars; digest `sha256:XYZ`, `md5:…` → `Err`). Planted: (a) keep Plain for the tag write -> map_edit_table red (row `tag: 1.20` → expected `tag: "1.20@…"`); (b) insert at `at - 1` -> map_edit_rescans red; (c) drop the guard -> guard_rejects_hostile red.
  files: crates/pin-helm/src/{edit.rs,lib.rs} · forbidden: network; `splice_value`/`splice_update` changes · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-helm --lib edit::` · depends: M8a.T11
- [ ] M8a.T13: lib.rs `resolve_map(ctx, m) -> Finding` (§F.12): `ImageRef::parse(&m.reference)` (discover guarantees Ok; an Err is `skipped (unparseable reference)`), `decide_image` → `Current` ok; `Pin`/`Repin` → `map_edit(m, None, d)`; `Update` → `map_edit(m, Some(tag), d)`; `Skip(r)` skipped; `Err(m)` unresolved; a `map_edit` `Err` → `unresolved (internal: unsafe edit)`; `line` = `m.line`, `reference`/`old` = `m.reference`, `new` = `new_ref`. RED (tests/plugin.rs): `map_tag_digest_pins` (M1, M2, M3), `map_digest_key_fills` (M4, M5 insertion, M6), `map_current_is_ok` (M7 current; M18 current), `map_moved_digest_repins_with_notice` (M7 stale, exact tag → `pinned` with the image-exact warn reason of M4b-3), `map_update_both_forms` (M19), `map_release_age_skip` (`min_age_days` on docker.io with young tags → `skipped (release age: …)`), `map_unresolved_passes_reason` (404 → `unresolved (… not found)`), `map_findings_have_at_most_two_edits` (property: ∀ finding over the maps fixture text: `edits.len() ≤ 2`, edits disjoint, no edit at an empty span unless it is the `insert_at` of the digest field). Planted: (a) use the tag line as `line` -> map_tag_digest_pins red; (b) on `Repin` drop the reason -> map_moved_digest_repins_with_notice red; (c) on `Update` keep the old tag in the digest-key form -> map_update_both_forms red.
  files: crates/pin-helm/src/lib.rs, crates/pin-helm/tests/plugin.rs · forbidden: changing `decide_image` · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-helm && git diff --quiet "$(git rev-list -1 --grep='^M7.T28:' HEAD)" -- crates/pin-core/src/oci/decide.rs` · depends: M8a.T12
- [ ] M8a.T14: pin-helm fixtures, properties and snapshots (§G.7): fixtures `strings.yaml`, `maps.yaml`, `multidoc.yaml`, `crlf.yaml` (CRLF bytes), `templated.yaml`, `update.yaml` under crates/pin-helm/tests/fixtures/; crates/pin-helm/tests/fixture_properties.rs: `byte_exact_over_all_fixtures` (bytes outside the pinned/updated findings' edit ranges identical), `idempotent_over_all_fixtures` (second run: no `pinned`/`updated`, file bytes equal), `rescan_over_all_fixtures` (the edited file re-scans; every scalar not touched keeps (path, value); every edited H2 value = `old@digest`; H3 per `map_edit_rescans`), `crlf_preserved`, `closure_over_all_fixtures` (∀ scalar with an image key and a non-null string value: exactly one row on its line; ∀ H3 group with non-empty repository: exactly one row on the repository line; ∀ row: one of the two), `checker_rejects_flipped_byte` (the byte-exact checker fails on a planted one-byte change); crates/pin-helm/tests/fixture_snapshots.rs: per fixture the pinned file and the human rows (insta, new snapshots only). RED: the properties fail on the stub-free code only if wrong — so: write fixtures + properties first, run against T13 code (expected green), then plant. Planted: (a) splice the H2 token including the trailing comment -> byte_exact_over_all_fixtures red; (b) re-append the digest to an already pinned tag -> idempotent_over_all_fixtures red; (c) write the new tag Plain on `--update` in the digest-key form -> rescan_over_all_fixtures red (its clause "every written tag has style ≠ Plain"); (d) drop the CR -> crlf_preserved red.
  files: crates/pin-helm/tests/{fixtures/*.yaml,fixture_properties.rs,fixture_snapshots.rs,snapshots/*.snap} (new) · forbidden: fixture names matching the default globs (invariant); changing src · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-helm && test -z "$(git ls-files | grep -E '(^|/)values([-.][^/]*)?\.ya?ml$')" && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M7.T28:' HEAD)" -- '*.snap')" && test -z "$(find crates -name '*.snap.new' -not -path '*/target/*')"` · depends: M8a.T13
- [ ] M8a.T15: config key `plugins.helm.values.tag-digest` (K pipeline, D142): keys.rs `name::HELM_VALUES_TAG_DIGEST` + KEYS row (§F.13: `Kind::Bool`, `Dflt::Bool(true)`, layers `R`, merge `Last`, class none, no env, no flag, doc "Append the digest to an image map's tag when it has no digest key (false: skip it)"); config/repo.rs `HelmTable.values: Option<HelmValues>` (`deny_unknown_fields`, kebab-case, field `tag_digest: Option<bool>`); config/mod.rs `PluginLayer.tag_digest: Option<bool>` merged last-wins; show.rs prints `plugins.helm.values.tag-digest = <v>` for a built helm (`own("values.tag-digest")`, origin from the layers) or when a table sets it; regenerate `crates/pin-toolkit/schemas/repo.schema.json` (`cargo run -q -p pin-toolkit -- config schema --repo > …`); README Settings reference row `| \`plugins.helm.values.tag-digest\` | bool | true | R | — | — | last | - |` (the one README line allowed before T20). RED: first add only the KEYS row → the drift tests go red (`readme_key_table_matches_registry`, `committed_schemas_match`, keys.rs `file_keys_are_the_renamed_set`, the merge-rule table test, `defaults_match_registry`); plus new tests: repo.rs `helm_values_table` (rows: `values = { tag-digest = false }` → `PluginLayer.tag_digest == Some(false)`; `values = { nope = true }` → `unknown field \`nope\``; `values = { tag-digest = "s3cr3t" }` → error naming `plugins.helm.values.tag-digest`/`invalid type` and NOT containing `s3cr3t` (D125)), config_layers.rs `tag_digest_repo_overrides_default` (no table → effective `true` and `config show` `plugins.helm.values.tag-digest = true  # default`-style origin; repo `false` → `false` with origin repo; a global file with `[plugins.helm]` is still rejected as today). Existing tests changed (named): keys.rs `FILE_KEYS` list (+1 name), config/mod.rs merge-rule table (+1 row `("plugins.helm.values.tag-digest", Last)`), config/repo.rs the D120 row `values = { tag-digest = true }` (now valid: moved into `helm_values_table`; the `helmfile` row stays an unknown field until M8c). Planted: (a) README row with default `false` -> readme_key_table_matches_registry red; (b) drop the merge of `tag_digest` (repo value lost) -> tag_digest_repo_overrides_default red; (c) echo the value in the type error -> helm_values_table red.
  files: crates/pin-core/src/keys.rs, crates/pin-toolkit/src/{config/repo.rs,config/mod.rs,show.rs}, crates/pin-toolkit/schemas/repo.schema.json, crates/pin-toolkit/tests/config_layers.rs, README.md (one table row) · forbidden: env var or CLI flag for the key; global-layer support; `helmfile.oci-digest` (M8c) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-core --all-features keys && cargo test -p pin-toolkit --all-features && cargo test -p pin-toolkit --all-features --test key_names && cargo test -p pin-toolkit --all-features --test readme_keys` · depends: M8a.T14
- [ ] M8a.T16: build helm into pin-toolkit (D132, D149): pin-toolkit Cargo.toml `helm = ["dep:pin-helm"]`, `default = ["gitlab-ci", "helm"]`, `pin-helm` optional dependency and dev-dependency; known.rs `compiled()` pushes `&HELM` after gitlab-ci (KNOWN order); enable.rs `selection` sets `tag_digest: pl.and_then(|pl| pl.tag_digest).unwrap_or(true)`. RED: tests/cli.rs `plugins_lists_compiled_and_known` expectation (`helm: enabled` + `  values-image: on — <help>` for `#[cfg(feature = "helm")]`), new tests/cli.rs `helm_defaults()` used by the full `config show` test (lines `plugins.helm.run = true`, `plugins.helm.files = [4 globs]`, `plugins.helm.ignore = []`, `plugins.helm.kinds.values-image = true`, `plugins.helm.values.tag-digest = true`), enable.rs `selection_reads_tag_digest` (`[plugins.helm] values = { tag-digest = false }` → `selection(eff, helm).tag_digest == false`; no table → true), tests/run.rs JSON keyset expectations (named in invariants), new tests/helm_values.rs `helm_runs_on_walked_values_file` (`#![cfg(all(feature = "gitlab-ci", feature = "helm"))]`: scratch repo with `charts/a/values.yaml` → one `helm:values-image pinned` row). Existing tests changed (named): tests/cli.rs `plugins_lists_compiled_and_known`, the full `config show` test (+ `helm_defaults()`), tests/run.rs `run-json-empty` keyset; any src/show.rs test listing built-plugin defaults. Run the whole pin-toolkit suite once with the feature on before GREEN is claimed: every other red is a stop-and-report. Planted: (a) push HELM before GITLAB_CI -> `compiled_plugins_are_known` stays green but a new known.rs test `compiled_in_known_order` red (add it); (b) `unwrap_or(false)` -> selection_reads_tag_digest red.
  files: crates/pin-toolkit/{Cargo.toml,src/known.rs,src/enable.rs,tests/cli.rs,tests/run.rs,tests/helm_values.rs (new)}, crates/pin-toolkit/src/show.rs (tests only, if needed), Cargo.lock · forbidden: changing KNOWN; changing gitlab-ci behaviour · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && cargo test -p pin-toolkit && cargo test -p pin-toolkit --no-default-features && cargo test -p pin-toolkit --no-default-features --features helm && cargo test -p pin-toolkit --no-default-features --features gitlab-ci` · depends: M8a.T15
- [ ] M8a.T17: pin-toolkit end-to-end through `execute` (tests/helm_values.rs; M7/M6 carry-overs; §E rows E1–E11): `two_plugins_human_and_json` (E1: walked `.gitlab-ci.yml` + `charts/a/values.yaml` + `deploy/values-prod.yaml` → rows of both plugins, per-plugin summary lines in human output, JSON `plugins` keys `{gitlab-ci, helm}` with partitioning summaries), `walked_file_claimed_twice_is_a_file_error` (E2: `.gitlab/ci/values.yml` → ErrorEntry under `gitlab-ci` (first in compiled order) with the existing D39 text, exit 2, other files still pinned), `explicit_file_claimed_twice_exits_before_run` (E3: `pin-toolkit .gitlab/ci/values.yml` → exit 2, existing text, file untouched, no registry request), `subcommand_claims_regardless` (E4: `pin-toolkit helm .gitlab/ci/values.yml` → helm rows), `pin_helm_alias_runs_helm` (E5), `kind_off_and_run_false` (E6: `--kind helm:values-image=off`; `[plugins.helm] run = false` → no helm entry), `tag_digest_false_end_to_end` (E7), `check_and_dry_run` (E8: `--check` exit 1, `--dry-run` bytes unchanged), `helm_parse_error_is_a_helm_error` (E9: unparseable values file → `plugins.helm.errors` one parse entry, exit 2), `helm_ignore` (E10), `control_chars_escaped` (E11: `image: "a\u{1b}[31m:1"` → human row escaped, JSON raw string per existing report rules), snapshots `helm_values__maps__pin__{human,json}` and `helm_values__strings__pin__{human,json}` (new). opt-in tests/live.rs `live_helm_values_pin` (PIN_CI_LIVE=1: `image: {repository: library/alpine, tag: "3.20"}` → `tag: "3.20@sha256:<64 hex>"`; without the var: returns early). All guard (green at RED): the behaviour exists since D39/T16. Planted (temporary, reverted): (a) push HELM before GITLAB_CI in known.rs -> walked_file_claimed_twice_is_a_file_error red (ErrorEntry under helm); (b) drop the per-plugin summary lines in the human renderer -> two_plugins_human_and_json red.
  files: crates/pin-toolkit/tests/{helm_values.rs,live.rs,snapshots/helm_values__*.snap} · forbidden: production code except the reverted plants (a needed fix is a stop-and-report) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && INSTA_UPDATE=no cargo test -p pin-toolkit --all-features --test helm_values && cargo test -p pin-toolkit --all-features --test live && bash scripts/gate.sh` · depends: M8a.T16
- [ ] M8a.T18: nix and gate (D150; M6 carry-over): nix/checks.nix — `trimmed` (gitlab-ci disabled) now expects `passthru.plugins == [ "helm" ]`; new `noPlugins = hmConfig { programs.pin-toolkit.plugins = { gitlab-ci.enable = false; helm.enable = false; }; }` expects `[ ]`; new assertion `(pkg.override { plugins = [ "helm" "gitlab-ci" ]; }).drvPath == pkg.drvPath` ("plugin order: same derivation", M6 carry-over); `d38` and `feature-matrix` include `-p pin-helm` and `cargo clippy -p pin-toolkit --no-default-features --features helm`; scripts/gate.sh: a `--no-default-features --features helm` clippy+test step for pin-toolkit and `cargo test -p pin-helm`. Layout: `plugins-helm` gets `bin = {pin-toolkit, pin-helm}` (no `pin-ci`) automatically from nix/layout.nix. RED: run `bash scripts/nix-check.sh` before editing checks.nix → `trimmed` assertion fails ("gitlab-ci disabled: trimmed build") = the red. Planted: (a) drop `lib.naturalSort` in nix/package.nix -> the order assertion red; revert. (b) `trimmed` expecting `[ ]` -> red (already seen).
  files: nix/checks.nix, scripts/gate.sh · forbidden: changing nix/package.nix, plugins.nix, layout.nix, hm-module.nix (they derive the plugin set from Cargo features) · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh && bash scripts/nix-check.sh` · depends: M8a.T17
- [ ] M8a.T19: SECURITY CHECKPOINT (review card, `review`; no production change unless a finding): reviewer confirms with evidence (§H checklist): no new credential source or path (`git diff "$BASE" -- crates/pin-core/src/oci/creds.rs crates/pin-core/src/net.rs crates/pin-core/src/net` empty; no `std::env`/`reqwest`/`RegistryClient` in crates/pin-helm/src); registry hosts from values files reach only the per-host OCI chain like C1 hosts (compose cannot route a credential of host A to host B: `registry: a` + `repository: b/x` → host `a`); the new key's messages name keys only; values text in rows is escaped (E11); the D148 guard bounds every written byte; scan is linear (no unbounded loop on adversarial input: `comment_start`, masking, grouping); `mask_templates` cannot make a non-template file lose a target silently except the documented `"}}"` case (ScanError, loud). Output: review notes at `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m8a-security-review.md` (not committed); a finding becomes a fix task (amend_plan) before T20.
  files: none (notes outside the repo) · forbidden: code changes in this task · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m8a-security-review.md` · depends: M8a.T18
- [ ] M8a.T20: README (as built): "Plugins" intro and table (`helm` built: values images; chart dependencies/helmfile planned), the `--only`/alias "not in this build" examples move to `github-actions`, the `.pin-toolkit.toml` example comment (`[plugins.helm]` no longer "unused until helm is built"; add `values = { tag-digest = true }`), the Security table rows for `plugins.helm.aliases` ("unused in this build: no kind reads it yet") and helm-repo credentials (unchanged meaning: nothing sent yet), a rewritten `## Plugin: helm` section (anchor kept) with subsections "Values images (values-image)" — matched keys, string vs map forms, O2 tag-digest default and opt-out, digest-key form, numeric tags quoted, skip reasons table, `global.imageRegistry` ignored, templated values, conflicts with gitlab-ci globs and how to resolve (`files`), the O2 risk (charts using `.tag` in labels/`semverCompare`) and the manual `helm template` check. Check: anchors + README drift tests. Planted: rename the `#plugin-helm` heading -> scripts/check-readme-anchors.sh red; revert.
  files: README.md · forbidden: code · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/check-readme-anchors.sh && cargo test -p pin-toolkit --all-features --test readme_keys --test key_names` · depends: M8a.T19
- [ ] M8a.T21: FINAL REVIEW (review card, Opus: `model: "anthropic/claude-opus-5-5"`): whole diff `git diff "$BASE"..HEAD` against this plan, §D/§E, spec H2/H3/O2/§6.9/§14.1; findings → fix tasks via amend_plan (each RED→GREEN) or recorded for T22 §14.1. Review notes at `/home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m8a-final-review.md`.
  files: none · forbidden: unreviewed fixes · check: `test -s /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/m8a-final-review.md` · depends: M8a.T20
- [ ] M8a.T22: spec close-out: header line ("M8a built (branch `m8a`, D132–D151 …); next: M8b"); §4 H2/H3 "as built" notes (tag required, reasons, row line, quoting), the M8 note (tag-digest re-added, `helmfile.oci-digest` still M8c), helm default files as built (values globs only; Chart.yaml/requirements/helmfile with M8b/M8c); §6.1 `default = ["gitlab-ci", "helm"]`; §6.9 masking limits (comment rule done, `"}}"` documented, masked-empty templated done, `insert_at`); §7.1 key row; §10 M8a ✓; §11 rows touched; §14.1: "Before M8" splice validation done, L3 items done, M7/M6 carry-overs done, review findings left open; decisions D132–D151 appended; plan ticks. Check: gate.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/plans/m8a-helm-values.md (ticks) · forbidden: code · check: `export CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh && test -z "$(git diff --name-only --diff-filter=MD "$(git rev-list -1 --grep='^M7.T28:' HEAD)" -- '*.snap')"` · depends: M8a.T21

## Design notes (not router tasks; read first)

### A. Motivation

Spec §4 H2/H3 and §10 M8a: Helm values files carry most container images of a Kubernetes deployment, as `image: "repo:tag"` strings or as `image: {registry, repository, tag, digest}` maps. Pinning them to digests closes the same supply-chain gap that C1 closes for CI images. O2 (owner): a map without a `digest:` key gets the digest appended to its tag by default; an existing `digest:` key is filled instead. M8a also pays the §14.1 debts that block any second plugin: per-finding splice validation, the masking limits, the empty-span insertion point, and the M7/M6 carry-overs that could only be tested with fake plugin ids.

### B. Approach

- **pin-core (T2–T6):** `run::pin_file` validates each finding's own splices; `yaml::mask_templates` ignores `{{` inside comments; a masked-empty block value is `templated`; `ScalarRef::insert_at` gives the insertion point of a block `key:` null; `Selection::tag_digest`.
- **pin-helm (T7–T14):** new crate, one kind. `values.rs` (pure) turns `yaml::scan(.., mask_templates: true)` nodes into `ValuesTarget::{Inline, Map, Skip}`; `edit.rs` (pure) builds the ≤ 2 splices of a map; `lib.rs` resolves `Inline` via `pin_inline_image` (C1 behaviour), `Map` via `decide_image` + `map_edit`, `Skip` without a request.
- **pin-toolkit (T15–T17):** the K pipeline for `plugins.helm.values.tag-digest`; cargo feature `helm` on by default; `selection` passes the flag; e2e with two real plugins.
- **nix/gate (T18):** checks follow the plugin set derived from Cargo features; carry-over assertions.
- Diff shape: ≈ 90 lines pin-core, ≈ 380 lines pin-helm, ≈ 60 lines pin-toolkit, ≈ 30 lines nix/scripts; tests ≈ 1900 lines.

### C. Decisions

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D132 | New crate `crates/pin-helm` (lib, pin-core `oci`+`yaml`); pin-toolkit feature `helm = ["dep:pin-helm"]`; `default = ["gitlab-ci", "helm"]` | §6.1 one crate per plugin; default = all built plugins; the nix default package (Cachix) = all features | helm code in pin-gitlab-ci (plugins never depend on each other, §5.1); non-default feature (spec default = all; HM `enable` defaults true) |
| D133 | Compiled kinds: `values-image` only; KNOWN keeps all three helm kinds | `--kind helm:chart-dependency=…` and config stay valid for a larger build (known.rs contract) | stub kinds without effect (O8: no key/kind without an effect) |
| D134 | Default files: `**/values.yaml`, `**/values.yml`, `**/values[-.]*.yaml`, `**/values[-.]*.yml`; no Chart.yaml-sibling requirement; Chart.yaml/requirements/helmfile globs arrive with M8b/M8c | values files outside chart dirs are common (helmfile, Argo, umbrella overrides); `scan` is pure on text (cannot look at siblings); Renovate parity | the full §4 list now (claims files no kind reads, widens the conflict surface); Chart.yaml-sibling filter (needs FS access in scan, misses env values files) |
| D135 | gitlab-ci/helm overlap (`.gitlab/ci/values.yml`, `values.gitlab-ci.yml`) follows D39 unchanged: walked → per-file error under the first claimant (gitlab-ci), exit 2; explicit → exit 2 before the run; fix via `plugins.<id>.files` | one file = one plugin (§5.1); the rule exists and is now tested with two real plugins | a precedence rule (silent choice of semantics) |
| D136 | H2: a non-null string scalar whose last path key matches `/image$/i` (ASCII, byte-based), any depth/document/sequence; the value must parse with a tag (`ImageRef.tag.is_some()`), else `skipped (no tag)` (tagless and digest-only alike); otherwise exactly C1 (`pin_inline_image`) | values are template inputs: `image: nginx` is often completed by a sibling `tag` or `.Chart.AppVersion`; pinning `nginx@sha256:<latest>` would render `nginx@sha256:…:1.2` | C1's tagless → `latest` pin (breaks composed templates); Renovate's sibling-tag completion (template shape unknown) |
| D137 | H3: a mapping under an image key with a non-empty `repository`; fields `registry`, `repository`, `tag`, `version`, `digest`, `sha`, `imageDigest`, first of each; tag field = `tag` if present else `version`; reference = `{registry}/{repository}` (registry non-empty) else `{repository}`, then `:{tag}` and `@{digest}` (non-null digest key) | what bitnami-style templates render (`printf "%s/%s:%s"`); `tag ?? version` = Renovate | requiring tag/version for recognition (silently drops appVersion maps; we report `skipped (no tag)`) |
| D138 | `global.imageRegistry` is ignored; each map resolves against its own registry; README says so | pull-through mirrors keep digests; umbrella/global overrides are per environment and outside the file's own meaning | skip every map when set (punishes the common mirror case); resolve against the global registry (wrong for environments that don't set it) |
| D139 | Written tag values are always quoted: Plain → `"…"`, Single/Double keep their quote; digest tokens keep Single/Double, Plain/null → bare `sha256:<d>` | spec literal `tag: "1.2.3@sha256:<d>"`; Helm renders an unquoted `1.20` as float `1.2`; `sha256:<hex>` is a plain string | keep Plain for tags (float trap on numeric tags) |
| D140 | A block `digest:` null is filled by inserting ` sha256:<d>` at `ScalarRef::insert_at` (byte after the `:`); never a splice at an empty span; a flow-mapping null digest → `skipped (empty digest key in flow mapping)` | §14.1 L3; the parser span quirks belong to core §6.9 | plugin-side offset arithmetic on the marker span (core knowledge leaks); inserting into flow mappings (separator/spacing cases, rare) |
| D141 | helm scans with `mask_templates: true`; core fixes: `{{` in a comment opens no mask (approximate per-line comment detection with quote tracking), a masked-empty block value is `templated`; a `"}}"` inside a template string stays a `ScanError` (loud) and is documented | §6.9 masking limits named for M8a; silent loss of targets is the worse failure | no masking for values (unquoted `{{ }}` mis-parses silently as flow maps); a Go-template tokenizer (M8c may need it; out of scope) |
| D142 | `plugins.helm.values.tag-digest`: bool, default `true`, repo layer only, merge last, no env/flag; `false` → maps without digest key and without a tag digest are `skipped (no digest key)` without a request; it never removes or blocks re-pinning an existing tag digest | O2 opt-out is a property of the repo's charts, not of a run; a pinned `tag@digest` must keep being checked for moves | env/CLI layers (no run-level need, more drift surface); skipping tag-pinned maps (hides moved digests) |
| D143 | `Selection` gains `pub tag_digest: bool` (`From<KindSet>` → true) | options reach `scan_selected` only through `Selection`; `image_paths` precedent | a generic options map in core (stringly; toml in core) |
| D144 | H3 row: `line` = repository line; `reference` = `old` = composed reference as written; `new` = composed new reference; `ignore_key` = composed reference | one stable anchor per map (also for skipped no-tag maps); ignore patterns read like image refs | tag line (absent for no-tag rows) |
| D145 | Skip precedence (first match): `templated` → `alias or tag` → `block scalar` → `multi-line scalar` → `unsupported digest key: <k>` → `no tag` → `digest in tag and digest key` → `empty digest key in flow mapping` → `no digest key` → `unparseable reference` (§F.7) | the most actionable reason first; deterministic rows | per-field reasons (several rows per map) |
| D146 | `sha`/`imageDigest` present (any value) → `skipped (unsupported digest key: <key>)`; non-null digest key and a tag digest → `skipped (digest in tag and digest key)` | spec H3 "later"; no guessing which digest the template uses | write tag-digest next to an empty `sha` (works for kube-prometheus-stack; deferred to the owner, §L.8) |
| D147 | `run::pin_file` validates each finding's own splices: bounds/char boundary → `unresolved (internal: invalid edit)`, self-overlap → `unresolved (internal: overlapping edits)` | §14.1 "Before M8"; a second plugin must not be able to panic `apply` or corrupt a file | `debug_assert` only (release writes garbage) |
| D148 | Charset guard on every written H3 value: tag `^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$` (Docker tag grammar), digest `^sha256:[0-9a-f]{64}$`; else `unresolved (internal: unsafe edit)` | registry text reaches a file only through a checked charset (M7 L7 precedent); quoting is then always safe | trusting `pick_latest_stable`/registry headers |
| D149 | The "known, not built" witness in tests moves to `github-actions` (T1, refactor first) | helm becomes built; the behaviour under test is unchanged | deleting the tests (loses coverage) |
| D150 | nix: no new nix code; checks follow the Cargo feature set; `trimmed` expectation, two-plugin order assertion, d38/feature-matrix lists | `nix/plugins.nix` derives plugins from Cargo (single source of truth) | per-plugin nix code |
| D151 | No new credential source: values images use the existing per-host OCI chain; security checkpoint T19 | §7.3 | — |

### Gate

| Principle | Result |
|---|---|
| RED before GREEN; one failing scenario at a time | PASS — stubs per task; T15's red is the set of drift tests for one scenario (key registered, not wired) |
| Planted violations for every new check | PASS — per task; T14/T17 are guard-style (checks over finished code): planted reds listed |
| Existing tests unchanged except named | PASS — T1, T6, T15, T16 lists (invariants); others → stop-and-report |
| Snapshots: only new | PASS — SNAPCHECK; toolkit fixture snapshots run `gitlab-ci` explicitly |
| stdout / JSON v1 / status / exit table | PASS — no schema change; new reasons only (§D); JSON `plugins` keyset grows by `helm` because it is enabled (spec §6.4 rule, not a schema change) |
| pin-core never reads env | PASS — T2–T6 are pure |
| No new external crates/deps | PASS — new workspace crate (spec §6.1) only; Cargo.lock +1 member |
| D38 | PASS — pin-helm via `decide_image`/`pin_inline_image`; gate/nix d38 extended (T7, T18); grep check in T11 |
| Credentials D37/D45/D67/D71 | PASS — no new path; T19 verifies |
| No secret in output; echo rule D125 | PASS — T15 test for the new key; E11 escaping |
| No real sleeps / no std Mutex across await | PASS — no async state added in pin-helm |
| Tests write under target / scratch | PASS — fixtures copied under `CARGO_TARGET_TMPDIR`; e2e in `repo()` |
| README in its task, spec last, anchors | PASS — one README row in T15 (drift test), rest T20; spec T22 |
| ≤ 50 production lines per task | PASS — largest: T9 (≈ 50), T12 (≈ 50), T7 (≈ 45 incl. boilerplate) |
| Byte-exact, idempotent | PASS — T14 properties; T2 safety net |
| Repo dogfood unaffected | PASS — no tracked file matches the helm globs (invariant) |

### Files to read first (implementor; not read while planning)

- Spec: §4 H2/H3 + M8 note (l.≈129–145), §6.2, §6.9 (l.≈560–585), §7.1 key registry, §14.1 (l.≈1510–1535), O2 (l.≈1448), D39, D120, D125, D130.
- pin-core: `src/yaml.rs` (`mask_templates`, `Walker::templated`, the `ScalarRef` construction ≈ l.456, tests ≈ l.980–1200), `src/run.rs` (`pin_file`, `mark_overlaps`, `overlaps`, `OVERLAP`), `src/edit.rs` (`Splice`, `apply`), `src/plugin.rs` (`Selection`, `Plugin`, `DynPlugin::plan`), `src/oci/decide.rs` (`decide_image`, `pin_inline_image`), `src/oci/image_ref.rs`, `src/keys.rs` (KEYS rows ≈ l.590–640, `FILE_KEYS` test ≈ l.850), tests/run_pin_file.rs (fake plugin).
- pin-gitlab-ci: `src/lib.rs` (plugin shape to mirror), `src/discover.rs` (`unsupported`, `yaml_target`, grouping of include mappings by `parent`), tests/common/mod.rs (`registry_client`, `MAPPED_HOSTS`, `FakeRegistry`, `fake_hex`), tests/fixture_properties.rs.
- pin-toolkit: `src/known.rs`, `src/enable.rs` (`selection`), `src/show.rs` (`plugin`, `own`), `src/config/{repo.rs,mod.rs}` (HelmTable, PluginLayer, merge, merge-rule table ≈ l.1320), tests/{cli.rs,config_layers.rs,exit_codes.rs,aliases.rs,run.rs,helm_oci.rs (e2e pattern),readme_keys.rs,support/}.
- nix/{checks.nix,package.nix,layout.nix,plugins.nix,hm-module.nix}, scripts/{gate.sh,nix-check.sh}.
- Research: /home/pallon/projects/pin-ci-images/.superpowers/sdd/2026-11-09-pin-toolkit/research-helm.md §4.

### Type checking

`cargo check`/`clippy -D warnings` per crate and feature set: pin-core (`--no-default-features` × {"" , oci, gitlab, yaml, oci+gitlab+test-support}), pin-helm, pin-toolkit (`--no-default-features`, `--features helm`, `--features gitlab-ci`, default). Expected rejections: the T6 field addition (every `Selection {…}` literal must be updated — the compiler lists them), the T7 `type Target` and `ValuesTarget` exhaustive matches (no `_` arm in `resolve`, so a new variant cannot be forgotten), `&'static str` reasons (no formatted reason text except `unsupported digest key: <k>` built from the two static keys), the `cfg(feature = "helm")` gates in known.rs/tests.

### Testing strategy (per layer)

1. **pin-core units** (T2–T6): pure; tables + generators; run_pin_file with a fake plugin.
2. **pin-helm pure units** (T8–T10, T12): discover tables, generators (§G.4), reason precedence, edit builder with re-scan property. No network.
3. **pin-helm plugin tests** (T11, T13): `DynPlugin::plan` with a wiremock registry through `Ctx` (D38: `RegistryClient` only in tests via `test-support`); request counting proves "no request for skips".
4. **pin-helm fixture properties + snapshots** (T14): byte-exact, idempotent, re-scan, closure, CRLF.
5. **pin-toolkit config** (T15): registry drift tests (README, schema, FILE_KEYS, merge table, defaults), parse/merge/show, echo rule.
6. **pin-toolkit binary e2e** (T16, T17): `execute` with walk, routing conflicts, multi-plugin output, aliases, JSON, snapshots.
7. **Live** (T17, opt-in `PIN_CI_LIVE=1`): docker.io only.
8. **nix** (T18): flake checks incl. layout per plugin set, HM trimming, d38, feature matrix.
- Not applicable: oracle/parity (no legacy helm implementation to compare against); Hub release-age timestamps beyond the one T13 test (decide_image is unchanged and tested in pin-core).

### D. Behaviour table

Digest `D` = the fake registry digest of the reference's (repo, tag); `D'` of the updated tag. "no req" = no registry request.

| # | Input (values file) | Row | File after |
|---|---|---|---|
| S1 | `image: nginx:1.25` | `pinned` | `image: nginx:1.25@D` |
| S2 | `image: "nginx:1.25"` | `pinned` | `image: "nginx:1.25@D"` |
| S3 | `sidecarImage: 'ghcr.io/o/a:v1'` | `pinned` | `'ghcr.io/o/a:v1@D'` |
| S4 | `image: nginx:1.25@D` | `ok` | unchanged |
| S5 | `image: nginx:1.25@<stale>` | as C1 (M4b-3: exact tag → `pinned` + warn reason) | digest replaced |
| S6 | `--update`: `image: nginx:1.25.3` | `updated` | `nginx:1.27.0@D'` |
| S7 | `image: nginx` | `skipped (no tag)`, no req | unchanged |
| S8 | `image: nginx@D` | `skipped (no tag)`, no req | unchanged |
| S9 | `image: "{{ .Values.r }}/nginx:1.25"` | `skipped (templated)`, no req | unchanged |
| S10 | `image: {{ .Values.image }}` (unquoted) | `skipped (templated)`, no req | unchanged |
| S11 | `image: \|` block | `skipped (block scalar)` | unchanged |
| S12 | `image: "nginx:` ⏎ `1.25"` | `skipped (multi-line scalar)` | unchanged |
| S13 | `image: ""`, `image:`, `image: ~`, `image: null` | no row | unchanged |
| S14 | `image: "Not A Ref"` | `skipped (unparseable reference)`, no req | unchanged |
| S15 | `images: nginx:1.25`, `imageName: x`, `imagePullPolicy: Always` | no row | unchanged |
| S16 | `IMAGE: nginx:1.25`, `- image: nginx:1.25` in a sequence, flow `{image: nginx:1.25}` | `pinned` each | appended |
| S17 | two documents | rows in both | both edited |
| S18 | `image: *ref` (alias) | no row (the anchor's definition is scanned where it is) | unchanged |
| S19 | `image: nginx:1.25 # c` | `pinned` | comment kept |
| S20 | CRLF file | as LF | CRLF kept |
| M1 | `image:` ⏎ `  repository: nginx` ⏎ `  tag: "1.25"` | `pinned` (line = repository) old `nginx:1.25` new `nginx:1.25@D` | `tag: "1.25@D"` |
| M2 | `tag: 1.20` (plain) | `pinned` | `tag: "1.20@D"` |
| M3 | `tag: '1.25'` | `pinned` | `tag: '1.25@D'` |
| M4 | `digest: ""` | `pinned` | `digest: "D"`, tag unchanged |
| M5 | `digest:` (null) `# c` | `pinned` | `digest: D # c` |
| M6 | `digest: ~` | `pinned` | `digest: D` |
| M7 | `digest: D` / stale | `ok` / M4b-3 re-pin | — / digest replaced |
| M8 | `registry: docker.io`, `repository: bitnami/nginx`, `tag: 1.25.3-debian-12-r0` | resolves `docker.io/bitnami/nginx:1.25.3-debian-12-r0` | per form |
| M9 | `registry: ghcr.io`, `repository: org/app` | host ghcr.io | per form |
| M10 | `registry: ""`, `repository: quay.io/x/y` | host quay.io | per form |
| M11 | `version: 1.2.3` (no tag key) | `pinned` | `version: "1.2.3@D"` |
| M12 | `tag: "1"` and `version: "2"` | tag used | tag written |
| M13 | no tag key / `tag: ""` / `tag:` | `skipped (no tag)`, no req | unchanged |
| M14 | `tag: "{{ .Chart.AppVersion }}"` or unquoted `tag: {{ … }}` | `skipped (templated)` | unchanged |
| M15 | `tag-digest = false`, no digest key, no tag digest | `skipped (no digest key)`, no req | unchanged |
| M16 | `sha: ""` / `imageDigest: …` present | `skipped (unsupported digest key: sha)` / `…: imageDigest` | unchanged |
| M17 | `digest: D` and `tag: 1.25@D` | `skipped (digest in tag and digest key)` | unchanged |
| M18 | `tag: "1.25@D"` (no digest key; also with `tag-digest = false`) | `ok`; stale → re-pin in the tag | — / tag digest replaced |
| M19 | `--update`, digest key / tag form | `updated` | `tag: "1.27.0"` + `digest: D'` / `tag: "1.27.0@D'"` |
| M20 | flow `image: {repository: nginx, tag: "1.25"}` | `pinned` | `tag: "1.25@D"` inside the braces |
| M20b | flow `{repository: nginx, tag: "1.25", digest: }` | `skipped (empty digest key in flow mapping)` | unchanged |
| M21 | `repository: "{{ .Values.g }}/x"` | `skipped (templated)` | unchanged |
| M22 | a used field block / multi-line | `skipped (block scalar)` / `(multi-line scalar)` | unchanged |
| M23 | `tag: *v` or `tag: !custom 1` | `skipped (alias or tag)` | unchanged |
| M24 | `foo: {repository: x, tag: "1"}`, `images: {repository: x, …}` | no row | unchanged |
| M25 | `repository: ""` | no row | unchanged |
| M26 | composed ref does not parse | `skipped (unparseable reference)` | unchanged |
| M27 | `global: {imageRegistry: m}` + map | resolved against the map's registry | per form |
| M28 | H2 string and H3 map in one file, several docs | both | both |
| M29 | `plugins.helm.ignore = ["docker.io/bitnami/*"]` | no row for matching composed refs | unchanged |
| M30 | release age / unresolved | `skipped (release age: …)` / `unresolved (<inner>)` | unchanged |
| X1 | own edits out of bounds / self-overlap (any plugin) | `unresolved (internal: invalid edit)` / `(internal: overlapping edits)` | other findings still written |
| X2 | `# a {{ c` ⏎ `image: nginx:1` ⏎ `b: }}`… | the `image` line is found (comment opens no mask) | pinned |
| X3 | H3 written value fails the D148 guard | `unresolved (internal: unsafe edit)` | unchanged |

### E. Scenario coverage

| Scenario | Check (task) |
|---|---|
| S1–S4, S6 | plugin.rs `string_pins_like_c1`, `string_current_is_ok`, `string_update` (T11) |
| S5 | fixture snapshot strings.yaml (stale digest row) + C1 tests (unchanged path) (T14) |
| S7–S15, S18 | values.rs `string_table` (T8), plugin.rs `skips_send_no_request` (T11) |
| S16, S17 | `strings_found_at_any_depth` (T8), fixture multidoc.yaml (T14) |
| S19, S20 | `byte_exact_over_all_fixtures`, `crlf_preserved` (T14) |
| S10, M14 (unquoted) | yaml.rs `masked_empty_value_is_templated` (T4) + `string_table`/`map_table` |
| M1–M3, M11, M20 | plugin.rs `map_tag_digest_pins` (T13), edit.rs `map_edit_table` (T12) |
| M4–M6 | `map_digest_key_fills` (T13), `digest_slot_table` (T10), yaml.rs `insert_at_table` (T5) |
| M7, M18 | `map_current_is_ok`, `map_moved_digest_repins_with_notice` (T13) |
| M8–M10, M12, M24–M28 | values.rs `map_table`, `compose_table`, `maps_found_property`, `global_image_registry_ignored` (T9) |
| M13, M16, M17, M20b, M21–M23 | `map_table` (T9), `digest_slot_table`, `reason_precedence` (T10) |
| M15 | `tag_digest_off_table` (T10), `tag_digest_reaches_scan` (T11), e2e `tag_digest_false_end_to_end` (T17) |
| M19 | `map_update_both_forms` (T13), fixture update.yaml (T14) |
| M29 | `ignore_matches_reference` (T11), e2e `helm_ignore` (T17) |
| M30 | `map_release_age_skip`, `map_unresolved_passes_reason` (T13) |
| X1 | run_pin_file `invalid_edit_bounds_unresolved`, `self_overlap_unresolved`, `valid_neighbours_still_written` (T2) |
| X2 | yaml.rs `comment_braces_do_not_mask`, `masked_ranges_skip_comments` (T3) |
| X3 | edit.rs `guard_rejects_hostile` (T12) |
| tag-digest key K pipeline | drift tests + `helm_values_table`, `tag_digest_last_wins` (T15), `selection_reads_tag_digest` (T16) |
| helm built / listing / defaults | `plugins_lists_compiled_and_known`, full `config show`, `helm_runs_on_walked_values_file` (T16) |
| E1 multi-plugin human + JSON | `two_plugins_human_and_json` (T17) |
| E2 walked conflict | `walked_file_claimed_twice_is_a_file_error` (T17) |
| E3 explicit conflict | `explicit_file_claimed_twice_exits_before_run` (T17) |
| E4–E10 | T17 tests of the same names |
| E11 control chars | `control_chars_escaped` (T17) |
| live | `live_helm_values_pin` (T17, opt-in) |
| nix plugin set, order, HM trim | T18 nix-check assertions |
| no credential path | T19 checklist |

### Properties (where a property is expressible)

- P-closure (T14): ∀ fixture, ∀ scalar s with `is_image_key(last key)` ∧ non-null string value ∧ not an H3 field: |rows on s.line from H2| = 1; ∀ H3 group with non-empty repository: |rows on repository line| = 1; ∀ row: it is one of these.
- P-byte-exact (T14): `old[i] == new[j]` outside the union of pinned/updated edit ranges (line_diff-style alignment).
- P-idempotent (T14): `run(run(f)) == run(f)` and the 2nd run has no `pinned`/`updated`.
- P-rescan (T12, T14): edited text re-scans; ∀ untouched scalar: (path, value) unchanged; ∀ written tag: style ≠ Plain and value = expected; ∀ written digest: value = `D`.
- P-edits (T13): ∀ H3 finding: `edits.len() ≤ 2`, disjoint, empty-span edit only at `insert_at`.
- P-no-request (T11): a file whose targets are all `Skip` → `received_requests() == []`.
- P-tag-digest (T10): `discover(t, false) ≠ discover(t, true)` exactly at maps without digest key and without tag digest.
- P-insert_at (T5): `insert_at = Some(a)` ⇒ empty span ∧ `text[..a].ends_with(':')`.
- P-mask (T3): masked ranges never start inside a comment; `check_mask` holds.
- P-discovery (T8, T9): generator-based: N generated image strings/maps ⇒ exactly N targets with the generated tokens/composed references.

### F. Snippets

**F.1 run.rs** (T2)
```rust
const INVALID: &str = "internal: invalid edit";
/// Each finding's own splices (§14.1 "Before M8", D147): out of bounds or
/// off a char boundary → INVALID; two own splices overlapping → OVERLAP.
fn mark_invalid(findings: &mut [Finding], text: &str) {
    for f in findings.iter_mut() {
        let bad = f.edits.iter().any(|s| s.start > s.end || s.end > text.len()
            || !text.is_char_boundary(s.start) || !text.is_char_boundary(s.end));
        let own_overlap = (0..f.edits.len()).any(|i| (i + 1..f.edits.len())
            .any(|j| overlaps(&f.edits[i], &f.edits[j])));
        if bad || own_overlap {
            unresolve(f, if bad { INVALID } else { OVERLAP }); // same reset as mark_overlaps
        }
    }
}
```
Factor the reset of `mark_overlaps` into `fn unresolve(f: &mut Finding, reason: &str)` (refactor inside T2; `mark_overlaps` behaviour unchanged).

**F.2 yaml.rs comment detection** (T3)
```rust
/// Byte index of the `#` that starts a YAML comment on `line`, if any: a `#`
/// at the line start or after a blank, outside '…' and "…" (a quote opens
/// only at the line start or after one of ` \t:[{,-`; `''` and `\x` escapes).
/// Approximate by design: a quoted scalar spanning lines is not tracked.
fn comment_start(line: &str) -> Option<usize>
```
In `mask_templates`: for a candidate `open`, let `ls` = start of its line, `le` = end of its line; skip the candidate (continue searching after `open + 2`) iff `comment_start(&text[ls..le]).is_some_and(|c| ls + c < open)`.

**F.3 yaml.rs masked-empty** (T4) — inside `Walker::templated(range, style)`:
```rust
if range.is_empty() {
    let s = range.start;
    if self.mask.is_empty() || self.src.as_bytes().get(s) != Some(&b':') { return false; }
    let rest = &self.src[s + 1..];             // masked text: blanks where templates were
    let blanks = rest.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count();
    let at = s + 1 + blanks;
    return self.mask.iter().any(|m| m.start <= at && at < m.end);
}
```
(`self.src` = the masked text; adjust to the walker's field names; flow nulls never start at `:`.)

**F.4 yaml.rs** (T5)
```rust
/// Block implicit null (`key:` without a value): the byte after the key's
/// `:` — the only place a value may be inserted (never splice at `span`).
/// `None` for every other scalar.
pub insert_at: Option<usize>,
// at construction:
let insert_at = (range.is_empty() && value.is_empty() && !in_flow
    && text.as_bytes().get(range.start) == Some(&b':')).then_some(range.start + 1);
```
The yaml.rs doc says the block marker sits AT the key's `:`; spec §14.1 L3 says "before the `:`". The T5 property (`text[..at].ends_with(':')`) decides: if the as-built marker is not the `:` byte, find the `:` by skipping blanks forward from the marker on the key line (and use the same rule in F.3).

**F.5 crates/pin-helm/Cargo.toml** (T7)
```toml
[package]
name = "pin-helm"
version.workspace = true
edition.workspace = true
license.workspace = true
publish = false

[dependencies]
pin-core = { workspace = true, features = ["oci", "yaml"] }

[dev-dependencies]
pin-core = { workspace = true, features = ["test-support"] }
tokio = { workspace = true, features = ["rt-multi-thread", "macros"] }
serde_json = { workspace = true }
wiremock = { workspace = true }
insta = { workspace = true }
globset = { workspace = true }
```

**F.6 values.rs types** (T7)
```rust
pub const FIELDS: [&str; 7] = ["registry", "repository", "tag", "version", "digest", "sha", "imageDigest"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field { pub line: usize, pub span: Range<usize>, pub value: String, pub style: Style }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DigestSlot {
    /// A digest token with a non-empty span (`""`, `~`, `null`, `sha256:…`).
    Token(Field),
    /// Block `digest:` null: insert ` <digest>` at `at` (`ScalarRef::insert_at`).
    Insert { at: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write { Tag, DigestKey(DigestSlot) }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageMap {
    pub line: usize,              // repository line (row anchor, D144)
    pub registry: Option<String>, // non-empty value only
    pub repository: String,
    pub tag: Field,               // the `tag` (or `version`) scalar
    pub reference: String,        // compose(...) as written
    pub write: Write,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValuesTarget {
    /// H2: the value token `text[start..end]` (quotes included).
    Inline { line: usize, start: usize, end: usize, value: String },
    /// H3.
    Map(ImageMap),
    /// Reported `skipped (<reason>)`; never resolved. `old` = the token (cut at
    /// the first line break) or the composed reference.
    Skip { line: usize, start: usize, old: String, reason: &'static str },
}
```
(`start` on every variant for the (line, start) sort; `Map` sorts by the repository span start.)

**F.7 reason precedence** (T8–T10)
```text
H2 scalar: templated → block scalar → multi-line scalar → unparseable reference → no tag → Inline
H3 group (used fields = registry, repository, tag field, digest):
  templated → alias or tag → block scalar → multi-line scalar → unsupported digest key: <sha|imageDigest>
  → no tag → digest in tag and digest key → empty digest key in flow mapping → no digest key
  → unparseable reference (compose, then ImageRef::parse; also tag None) → Map
null(s) := s.value.is_empty() || (s.style == Plain && ["~","null","Null","NULL"].contains(&s.value))
```

**F.8 compose** (T9)
```rust
fn compose(registry: Option<&str>, repository: &str, tag: &str, digest: Option<&str>) -> String {
    let mut s = match registry.filter(|r| !r.is_empty()) {
        Some(r) => format!("{r}/{repository}"),
        None => repository.to_string(),
    };
    s.push(':'); s.push_str(tag);               // tag may already carry `@sha256:…`
    if let Some(d) = digest { s.push('@'); s.push_str(d); }
    s
}
```

**F.9 ignore_key** (T11): `Inline` → `value`; `Map` → `reference`; `Skip` → `old`.

**F.10 tests/common/mod.rs** (T11): `start_registry() -> MockServer` (`/v2/.+` responder: HEAD/GET manifests → `Docker-Content-Digest: sha256:<fake_hex(repo:tag)>`; `/tags/list` → a fixed list per repo, e.g. nginx `[1.25, 1.25.3, 1.27.0, latest]`); `client(server)` mapping `docker.io`, `registry-1.docker.io`, `ghcr.io`, `quay.io` to the mock (copy the `MAPPED_HOSTS` approach of pin-gitlab-ci); `ctx(server, update: UpdatePolicy) -> Ctx` (`Ctx::new(..).with_oci(Ok(client))`); `digest_of(repo, tag) -> String`; `plan(text, sel) -> Vec<Finding>` (`DynPlugin::plan` on `Helm`).

**F.11 edit.rs** (T12)
```rust
pub struct MapEdit { pub new_ref: String, pub edits: Vec<Splice> }

pub fn map_edit(m: &ImageMap, new_tag: Option<&str>, digest: &str) -> Result<MapEdit, &'static str> {
    let base = new_tag.unwrap_or_else(|| m.tag.value.split('@').next().unwrap_or(""));
    if !tag_ok(base) || !digest_ok(digest) { return Err("internal: unsafe edit"); }
    let quote = |v: &str, st: Style| match st { Style::Single => format!("'{v}'"), _ => format!("\"{v}\"") };
    let mut edits = Vec::new();
    match &m.write {
        Write::Tag => edits.push(Splice::replace(m.tag.span.start, m.tag.span.end,
            quote(&format!("{base}@{digest}"), m.tag.style))),
        Write::DigestKey(slot) => {
            if new_tag.is_some() {
                edits.push(Splice::replace(m.tag.span.start, m.tag.span.end, quote(base, m.tag.style)));
            }
            edits.push(match slot {
                DigestSlot::Token(f) => Splice::replace(f.span.start, f.span.end, match f.style {
                    Style::Single | Style::Double => quote(digest, f.style),
                    _ => digest.to_string() }),
                DigestSlot::Insert { at } => Splice::replace(*at, *at, format!(" {digest}")),
            });
        }
    }
    let new_ref = compose(m.registry.as_deref(), &m.repository, base, Some(digest));
    Ok(MapEdit { new_ref, edits })
}
```
(Check the real `Splice` constructor names in edit.rs; `compose` from values.rs.)

**F.12 resolve_map** (T13)
```rust
async fn resolve_map(ctx: &Ctx, m: &ImageMap) -> Finding {
    let mut f = finding(m.line, &m.reference); // status Unresolved, no edits
    let Ok(r) = ImageRef::parse(&m.reference) else { return skipped(f, "unparseable reference") };
    let (status, tag, digest) = match decide_image(ctx, &r).await {
        Ok(ImageDecision::Current) => { f.status = Status::Ok; return f; }
        Ok(ImageDecision::Pin { digest }) => (Status::Pinned, None, digest),
        Ok(ImageDecision::Repin { digest, reason, notice }) => {
            f.reason = Some(reason); f.notice = notice; (Status::Pinned, None, digest) }
        Ok(ImageDecision::Update { tag, digest }) => (Status::Updated, Some(tag), digest),
        Ok(ImageDecision::Skip(r)) => return skipped(f, r),
        Err(msg) => { f.reason = Some(msg); return f; }
    };
    match map_edit(m, tag.as_deref(), &digest) {
        Ok(e) => { f.status = status; f.new = Some(e.new_ref); f.edits = e.edits; }
        Err(why) => f.reason = Some(why.to_string()),
    }
    f
}
```

**F.13 keys.rs row** (T15)
```rust
pub const HELM_VALUES_TAG_DIGEST: &str = "plugins.helm.values.tag-digest";
Key::new(
    name::HELM_VALUES_TAG_DIGEST,
    Kind::Bool,
    Dflt::Bool(true),
    R,
    "Append the digest to an image map's tag when it has no digest key (false: skip it)",
)
.merge(Merge::Last),
```

### G. Test data

- **G.1 comment_start rows** (T3): `# a {{ b` → 0; `a: b # c {{` → 5; `a: b#{{ c }}` → None; `a: "x #{{ y }}"` → None; `a: 'it''s # x' # y` → 15; `a: "q\" # x" # y` → 13; `  # {{` → 2; `- "#" # {{` → 6; `` → None. Generator: lines from {plain, quoted with `#`, comment with `{{`, template `{{ .x }}`} × 200 fixed-seed LCG files.
- **G.2 insert_at rows** (T5): `digest:\n` → Some(7); `digest:   # c\n` → Some(7); `a:\n  digest:\n` → Some(12); `digest: ""` → None; `digest: ~` → None; `{digest: }` → None; `{digest}` → None; `digest: &a\n` → None; `digest: !!null\n` → None (documented).
- **G.3 string rows** (T8): S1–S20 inputs of §D; each with the expected `ValuesTarget` (exact spans computed in the test from `find` of the token).
- **G.4 generator** (T8, T9): fixed-seed LCG; documents 1–3; nesting depth 0–3 of mappings/sequences (block or flow); image strings from a pool (`nginx:1.25`, `"ghcr.io/o/a:v1"`, `'quay.io/x/y:2'`, `nginx:1.25@sha256:<64 hex>`); maps with permuted field order and optional registry/digest; noise keys (`images`, `imageName`, `foo`). Expected targets come from the generator's own record, not from `discover`.
- **G.5 map rows** (T9, T10): M1–M29 inputs; compose rows: (`docker.io`, `bitnami/nginx`, `1.25`) → `docker.io/bitnami/nginx:1.25`; (None, `nginx`, `1.25@sha256:D`) → `nginx:1.25@sha256:D`; (`""`, `quay.io/x`, `2`) → `quay.io/x:2`; (`r:5000`, `a/b`, `1`, `sha256:D`) → `r:5000/a/b:1@sha256:D`.
- **G.6 map_edit rows** (T12): Write::Tag × tag style {Plain, Single, Double} × new_tag {None, `1.27.0`} × tag with/without existing `@D0`; DigestKey × slot {Token Plain `~`, Token Double `""`, Token Single `''`, Token Plain `sha256:D0`, Insert} × new_tag {None, `1.27.0`}.
- **G.7 fixtures** (T14): `strings.yaml` (S1–S4, S7–S9, S11–S16, S19; one stale), `maps.yaml` (bitnami-style block maps M1–M13, M15-free, M16, M17, M20, M20b, M21–M27), `multidoc.yaml` (2 docs, anchors/aliases, S17/S18/M28), `crlf.yaml` (S1, M1, M5 with `\r\n`), `templated.yaml` (S9, S10, M14, M21, X2 comment case), `update.yaml` (S6, M19 both forms; run with `--update`).

### H. Spec rows (exact) and security checklist

- H2: "`values-image` | key matching `/image$/i` with a string value `repo:tag[@sha256:…]` (any depth, any document) | OCI | `image: \"repo:1.2@sha256:<d>\"`, same as C1 | value overlaps a masked `{{ }}` (§6.9) → `skipped (templated)` | M8a"
- H3: "map `image: {registry?, repository, tag|version, digest?}` | OCI | an existing `digest:` key is filled (`digest: sha256:<d>`) and the tag kept. **No `digest:` key → `tag: \"1.2.3@sha256:<d>\"` by default** (O2, owner); opt-out `plugins.helm.values.tag-digest = false` → `skipped (no digest key)` | empty `tag` (chart uses `appVersion`) → skipped. `sha:`/`imageDigest` variants → skipped (later)."
- O2: "Always write `tag: \"1.2.3@sha256:<d>\"` by default … An existing `digest:` key is still filled instead (tag kept). Known risk, accepted: charts that use `.tag` in labels or `semverCompare`."
- T19 checklist: (1) creds/net diff empty; (2) no env/reqwest/RegistryClient in pin-helm/src; (3) compose host routing = `ImageRef::parse` host; (4) key messages: names only; (5) row escaping; (6) D148 guard; (7) linear scans; (8) no silent target loss from masking except the documented `"}}"` ScanError.

### I. Interactions

- gitlab-ci: shares `pin_inline_image`/`decide_image`/memo — a values image and a CI image with the same (host, repo, tag) cost one request per run (memo §6.7).
- Routing D39 now has two real claimants: KNOWN order (gitlab-ci first) decides the ErrorEntry owner.
- JSON `plugins` keyset gains `helm` whenever enabled (spec §6.4 rule).
- M8b will add Chart.yaml globs and `chart-dependency`; M8c helmfile `.gotmpl` will rely on T3/T4 masking (its `"}}"` limit may need a tokenizer then).
- K: the new key follows every drift test; `plugins.helm.helmfile.oci-digest` stays an unknown field (M8c).

### Planted violations (summary; tick in the commit body when the red was seen)

- [ ] T1 exit_codes row 11 text → red · [ ] T2 (a) (b) · [ ] T3 (a) (b) · [ ] T4 (a) (b) · [ ] T5 (a) (b) · [ ] T6 · [ ] T7 (a) (b) · [ ] T8 (a)–(d) · [ ] T9 (a)–(d) · [ ] T10 (a)–(c) · [ ] T11 (a) (b) · [ ] T12 (a)–(c) · [ ] T13 (a)–(c) · [ ] T14 (a)–(d) · [ ] T15 (a)–(c) · [ ] T16 (a) (b) · [ ] T17 (a) (b) · [ ] T18 (a) (b) · [ ] T20 anchor

### J. Coverage gap (run by hand)

- Whether a chart's templates honour `digest:` or a tag digest cannot be known from values (spec H3): before relying on it, `helm template <chart> -f values.yaml | grep image:` must show `…@sha256:` — README (T20) states it; the human runs it once on a bitnami chart (digest key) and on a chart without one (tag form).
- Registries other than docker.io are only faked (live test = docker.io).
- aarch64-linux/darwin nix builds run only in CI (`nix-check.sh` evaluates them).
- `global.imageRegistry` mirrors: digest equality is a property of the mirror (documented, not testable).
- `comment_start` is approximate for quoted scalars spanning lines (documented in code and spec).

### K. Risks

1. Hidden assumptions that helm is unbuilt or that the JSON plugin keyset is `{gitlab-ci}` in tests beyond the T1/T16 lists → stop-and-report rule; T16 runs the whole suite in four feature sets.
2. False positives in non-Helm `values*.yaml` (any `*image` key): only `skipped`/pins of real images; remedy `plugins.helm.files`/`ignore`/`run = false`; README.
3. O2 tag-digest breaks charts using `.tag` in labels or `semverCompare` (accepted risk; opt-out documented).
4. Masking change regresses a gitlab-ci test? No — gitlab-ci does not mask (T3–T5 checks also run `cargo test -p pin-gitlab-ci`).
5. Cargo.lock / nix: the new crate must be committed before `nix-check.sh` (it refuses untracked files).
6. Fixture names matching the default globs would make the repo's own dogfood run pick them up → invariant check.

### L. Open for main (with recommendation)

1. Default files = values globs only (no Chart.yaml/helmfile until M8b/M8c), no Chart.yaml-sibling requirement — **recommend as planned (D134)**.
2. Same file claimed by gitlab-ci and helm → existing D39 error, no precedence — **recommend D135**.
3. `global.imageRegistry` ignored (resolve each map's own registry) — **recommend D138**; alternative: skip maps when it is set.
4. Composition `{registry}/{repository}` verbatim when registry non-empty, repository may carry a host otherwise — **recommend D137**.
5. `tag` wins over `version` (key presence decides; empty `tag` → no tag) — **recommend D137**.
6. Written tags always quoted (Plain → `"…"`), also on `--update` in the digest-key form — **recommend D139**.
7. H2 requires a tag: tagless and digest-only strings (and digest-only maps) → `skipped (no tag)`, deviating from C1's tagless → `latest` pin — **recommend D136** (owner call: spec says "same as C1").
8. `sha:`/`imageDigest` present → skipped (spec "later"); note: kube-prometheus-stack has `sha: ""` on every image, so its maps stay unpinned until then — **recommend follow the spec now**; alternative: ignore an EMPTY `sha` and use the tag form.
9. Maps without tag (`image: {repository: x}`) → a visible `skipped (no tag)` row rather than no row — **recommend row**.
10. Templated: helm masks; core fixes the comment and masked-empty cases now, `"}}"` inside template strings stays a loud ScanError (documented) — **recommend D141**.
11. Kinds now: `values-image` only — **recommend D133**.
12. Crate/feature: `crates/pin-helm`, feature `helm` in the default set, nix derived from Cargo — **recommend D132/D150**.
13. `plugins.helm.values.tag-digest`: repo layer only, no env/CLI flag — **recommend D142**.
14. `Selection.tag_digest` field in core (touches 6 existing test literals) — **recommend D143**.
15. Flow-mapping null `digest:` → skipped rather than inserted — **recommend D140**.

### Orchestrator decisions on Open for main (2026-11-15)

1–5, 7–15: accepted as recommended. On 4 (tagless/digest-only H2 → `skipped (no tag)`, departs from C1's `latest`): accepted — chart templates commonly fall back to `.Chart.AppVersion` for an empty tag, so `latest` would pin the wrong image; the reason text says so (`skipped (no tag; the chart may use its appVersion)` or similar). Spec H2 "same as C1" gets this exception in T22.
6. CHANGED: a map whose `sha`/`imageDigest` key is EMPTY (`""`/null) is treated as if that key were absent → the O2 default form `tag: "X@sha256:<d>"` (or skipped when `tag-digest = false`). Reason: an empty default only works with a template that appends the digest conditionally (`{{ if .sha }}@sha256:{{ .sha }}{{ end }}`), so the tag@digest form is safe and pins e.g. every kube-prometheus-stack image. A NON-empty `sha`/`imageDigest` stays `skipped` (unknown digest format, spec). Fixture rows for both; README note.
3. `global.imageRegistry` ignored: README says the digest is taken from the registry written in the image value (a pure mirror serves the same digest; a rebuilding mirror does not).
