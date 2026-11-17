# Plan: df1-fixes-1
<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->
Request: Implement DF1 fix batch 1 (.superpowers/sdd/2026-11-12-df1-fixes/brief.md items 1–8 plus the owner's credential-tier rule) as specified in .superpowers/sdd/2026-11-12-df1-fixes/design.md, revised after .superpowers/sdd/2026-11-12-df1-fixes/plan-review.md (design §13 maps every finding H1–H5, M1–M7, L1–L12, N1–N6 to its task). READ IT FIRST: it fixes every name, schema key, precedence table, message text and test name; do not redesign. Base: branch fix-docker-auth 34683b0 (config.json `auth` hotfix + 0.1.1). Three lanes for parallel worktrees: lane T (pin-toolkit) M1 -> M5b -> M5a -> M6; lane P (pin-core plugin.rs + pin-gitlab-ci) M2; lane C (pin-core net/creds, strictly sequential) M3r -> M3a-1 -> M3a-2 -> M3b -> M4a-1 -> M4a-2 -> M4a-3 -> M4b -> M4c-1 -> M4c-2. Start M1, M2 and M3r in parallel; M5b starts once M1 and M2 are merged; M5a once M5b and M4c-2 are merged; M6 last. Merge order, each branch rebased on the previous merge: M1, M2, M3r, M3a-1, M3a-2, M3b, M5b, M4a-1, M4a-2, M4a-3, M4b, M4c-1, M4c-2, M5a, M6 (M5b may merge anywhere after M1 and M2; its files are disjoint from lane C). M3r goes first in lane C because it fixes existing behaviour (credentials that follow redirects and tag-list links to other hosts). No release is cut between merges, so README text written in M4a-3 may already describe the final credential order that M4c-2 completes.
Invariants:
  - Cargo env for every check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH"` (this is the main checkout's cache, which worktrees share). The last task of every milestone also runs `bash scripts/gate.sh`
  - RED first: before any production code, each task's new tests are seen failing on an assertion. A task that introduces new symbols first adds compiling stubs (new fields unwired, new functions returning a wrong value such as `None`, empty, `false` or `Err("stub")`), so its RED is an assertion failure. Only tasks marked "API-shape" may count a compile error as RED. A test marked "guard (green at RED)" pins behaviour that already holds: it passes from the start, and its planted violation is its red. Note "red seen: <test>: <failure>" in the commit body
  - Every new check gets the planted violation listed in its task. It must be seen red once and then reverted. Note "planted: <what> -> red seen" in the commit body
  - Existing tests stay unchanged except where a task names the test and the reason. Insta snapshots stay unchanged (INSTA_UPDATE=no). stdout, JSON report v1 and the exit-code table stay unchanged (new usage errors exit 2)
  - pin-core never reads the process environment. Every new env input (DOCKER_CONFIG, REGISTRY_AUTH_FILE, XDG_RUNTIME_DIR, XDG_CONFIG_HOME, PATH, the credential-helper environment, PIN_TOOLKIT_GITIGNORE, PIN_TOOLKIT_DEBUG) enters through Process.env, then config::env or ResolverEnv::from_vars. The existing test-support readers `Creds::load_from` and `ResolverEnv::from_process` stay as they are. A credential-helper child gets `env_clear()` plus the allow-listed HelperEnv, never the inherited process env
  - No new crates, no new direct dependencies and no new Cargo.lock packages (libc is not added, so helper grandchildren are not killed: D72). The only manifest feature change is tokio "time" on pin-core (M3a-1). tokio "process" is forbidden
  - Credentials stay on their origin (D71, revised after the M3r security review): no request with a body and no token-endpoint request follows a cross-origin 307/308 (bodiless registry requests may, with Authorization stripped), the GitLab client follows same-origin redirects only (plus the same-host http -> https upgrade), no client follows https -> http or more than 10 redirects or sends a Referer, a 401 challenge from another origin than the request is refused, tag-list paging never leaves the base origin, and an https registry never gets an http token realm
  - No secret value in stdout, stderr, debug lines or error texts. Leak tests plant `SECRET-VALUE` markers. Debug lines are built only from the allow-listed fields (design §5). Failure reasons are fixed texts: no serde, io or helper output inside a reason
  - No real sleeps in tests: every test that can retry injects FakeClock (NetConfig.clock) and finishes in < 1 s. The helper timeout test may wait up to its 200 ms timeout
  - Never hold a std `Mutex` guard across `.await` (the current-thread runtime deadlocks). clippy `await_holding_lock` runs in the gate
  - Tests write only under target/ (CARGO_TARGET_TMPDIR, or the existing repo()/tmp()/fresh_home helpers), never under crates/
  - The spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md is edited only in M6. The milestone that changes a behaviour edits its README section and keeps existing anchors (scripts/check-readme-anchors.sh)
  - Each milestone diff stays reviewable (target <= 400 changed lines). A task with more than ~50 lines of production change is split. An item first used by a later milestone carries `#[cfg_attr(not(test), allow(dead_code))] // used from <milestone>`, and that milestone removes the mark (its check greps for it)
  - Review required (security, t2) before accepting M3r, M3a-1, M3a-2, M3b, M4a-1, M4a-2, M4a-3, M4b, M4c-1, M4c-2 and M5a (redirects, retry on every authenticated request, debug output, credential selection, refresh-token body, helper execution, leak tests)

## M1: Toolkit walk scope (cwd default, --repo-root), .gitignore opt-out ([walk] gitignore, PIN_TOOLKIT_GITIGNORE, --no-gitignore), default concurrency 4 (~390 lines). (branch: milestone; depends: —)
Acceptance: from a subdirectory without PATHS only that subtree is walked, with display paths relative to the cwd and `rel` (globs, ignore) relative to the git root; `--repo-root` walks the git root; `--repo-root <PATH>` exits 2 with `pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)`; `[walk] gitignore = false` (global or repo file), `PIN_TOOLKIT_GITIGNORE=false` and `--no-gitignore` walk git-ignored files while `.ignore` entries stay hidden; `[walk] other = 1` is rejected (deny unknown keys); config show prints `walk.gitignore = true  # default` and `concurrency = 4  # default`, and with `--no-gitignore` and `--origin` it prints `walk.gitignore = false  # cli`; README Usage, Which files are pinned, Configuration and both global-file key lists describe all of it; gate.sh green
- [x] M1.T1: API-shape RED: walk.rs unit tests `default_walk_is_cwd`: tree() fixture, cwd = root/ci, `WalkOpts::default()`; displays == [".gitlab-ci.yml"], rels == [Some("ci/.gitlab-ci.yml")]. `repo_root_walks_root`: cwd = root/ci, from_root: true; it lists the same 3 files as root_walk_respects_gitignore_and_hidden. Change only the call in `display_relative_to_cwd` to `WalkOpts { from_root: true, ..WalkOpts::default() }`, keeping its assertions (reason: it now pins --repo-root, design §1). GREEN: add `pub struct WalkOpts { pub from_root: bool, pub gitignore: bool }` with Default (false, true) and the signature `inputs(cwd, root, paths, opts)` / `inputs_with(.., opts, exists)`. The walk starts at root when from_root, else at cwd. Every other caller passes `WalkOpts::default()`, including lib.rs. Planted: start the walk at root unconditionally -> default_walk_is_cwd red.
  files: crates/pin-toolkit/src/walk.rs, crates/pin-toolkit/src/lib.rs · forbidden: changing the display or rel rules; changing any other existing walk test; touching config or cli · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --lib walk::` · depends: —
- [x] M1.T2: RED: new tests/walk_scope.rs (`#![cfg(feature = "gitlab-ci")]`, `mod support;`). Fixture: repo() with root/.gitlab-ci.yml and root/ci/.gitlab-ci.yml, each `image: alpine:3.20`, resolved through support::fakes and a wiremock registry as in tests/run.rs. Tests: `subdir_run_walks_only_the_subdir` (guard (green at RED): M1.T1 already walks the cwd; cwd ci, `--dry-run`: the report names `.gitlab-ci.yml` and no `../`); `repo_root_flag_walks_the_repo` (cwd ci, `--repo-root --dry-run`: both files, shown as `../.gitlab-ci.yml` and `.gitlab-ci.yml`); `repo_root_with_paths_is_usage_error` (exit 2, stderr == "pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)\n", stdout empty). GREEN: cli.rs `Opts.repo_root: bool` (`#[arg(long, global = true)]`, help "Walk from the git root instead of the current directory (no PATHS)"). In lib.rs::run_mode, raise the usage error before walk::inputs and pass `WalkOpts { from_root: cli.opts.repo_root, gitignore: true }`. Planted: (a) ignore the flag -> repo_root_flag_walks_the_repo red; (b) lib.rs passes `from_root: true` always -> subdir_run_walks_only_the_subdir red.
  files: crates/pin-toolkit/tests/walk_scope.rs (new), crates/pin-toolkit/src/cli.rs, crates/pin-toolkit/src/lib.rs · forbidden: a config or env twin for --repo-root (CLI only, D62); applying --repo-root to explicit PATHS · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --test walk_scope && cargo test -p pin-toolkit --lib cli::` · depends: M1.T1
- [x] M1.T3: RED: walk.rs unit tests `no_gitignore_lists_ignored_files`: tree() has `.gitignore` = "ignored/"; with `WalkOpts { from_root: true, gitignore: false }` the `ignored/` CI file is listed. `dot_ignore_still_hides_without_gitignore` (guard (green at RED): `.ignore` is honoured today): a `.ignore` with "hidden.yml"; with gitignore false, hidden.yml is still absent. GREEN: `walk(dir, gitignore)` applies `WalkBuilder::git_ignore(g).git_global(g).git_exclude(g)`; `.ignore(true)`, hidden(false) and the .git filter stay unchanged; explicit directory PATHS use the same flag. Planted: (a) drop git_exclude/git_ignore(g) (constant true) -> no_gitignore_lists_ignored_files red; (b) `.ignore(g)` instead of `.ignore(true)` -> dot_ignore_still_hides_without_gitignore red.
  files: crates/pin-toolkit/src/walk.rs · forbidden: disabling .ignore files; following symlinks · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --lib walk::` · depends: M1.T1
- [x] M1.T4: RED, config layer for gitignore. Add rows to config/mod.rs `fields()`/fold tests (gitignore folds last-wins, default true), to env.rs `env_vars_map_to_fields` (PIN_TOOLKIT_GITIGNORE=false -> Some(false)) and `env_rejects_bad_values` (PIN_TOOLKIT_GITIGNORE=maybe -> the existing boolean error), and to cli.rs `cli_flags_map_to_layer` (`--no-gitignore` -> Some(false)). In tests/config_layers.rs add `walk_gitignore_layers`: global `[walk] gitignore=false` -> false; repo true over global -> true; env false over repo -> false; `--no-gitignore` -> false; `[walk] other = 1` in the repo file -> the existing unknown-field Fatal. Stubs first: the new fields exist unwired. GREEN: `Layer.gitignore: Option<bool>`; `Effective.gitignore: bool` (default true); `WalkTable { gitignore: Option<bool> }` with deny_unknown_fields as `walk` in RepoFile and GlobalFile; env const GITIGNORE added to KNOWN_VARS (array length +1); cli `--no-gitignore` (`#[arg(long, global = true)]`) -> Some(false); lib.rs passes `eff.gitignore` into WalkOpts. Planted: drop the env mapping -> env_vars_map_to_fields red.
  files: crates/pin-toolkit/src/config/mod.rs, crates/pin-toolkit/src/config/env.rs, crates/pin-toolkit/src/config/repo.rs, crates/pin-toolkit/src/config/global.rs, crates/pin-toolkit/src/cli.rs, crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/config_layers.rs · forbidden: a positive --gitignore twin (T-D8); adding walk to GLOBAL_ONLY; changing existing rows of the field tables · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --lib && cargo test -p pin-toolkit --test config_layers` · depends: M1.T2, M1.T3
- [x] M1.T5: RED: config show gets the line `walk.gitignore = true  # default` (with origins `# global` / `# repo` / `# env` / `# cli` as for other scalars). Update the exact-text expectations in show.rs tests and in tests/cli.rs `config_show_prints_defaults` (reason: a new key in config show, design §2). New in tests/cli.rs: `config_show_origin_walk_gitignore` (`pin-toolkit --no-gitignore config show --origin` prints the line `walk.gitignore = false  # cli`). In tests/walk_scope.rs add `no_gitignore_flag_walks_ignored` (a .gitignore'd CI file is resolved only with `--no-gitignore`) and `repo_config_gitignore_false` (the same via `[walk] gitignore = false` in .pin-toolkit.toml). GREEN: show.rs renders the line next to `concurrency`. Planted: render the line without the origin -> config_show_origin_walk_gitignore red.
  files: crates/pin-toolkit/src/show.rs, crates/pin-toolkit/tests/cli.rs, crates/pin-toolkit/tests/walk_scope.rs · forbidden: changing any other config show line · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --lib show:: && cargo test -p pin-toolkit --test cli --test walk_scope` · depends: M1.T4
- [x] M1.T6: RED: change the expectations that pin the default 8 to 4: config/mod.rs:594 (`d.concurrency == 4`), show.rs:279 and :571, tests/cli.rs:173, and tests/config_layers.rs:424, :480, :532, :533 and :534. Reason: owner decision D64. See them red. GREEN: `DEFAULT_CONCURRENCY = 4`; the cli.rs doc comment becomes "(default 4)"; README :225 `--concurrency` row (default `4`) and :481 the global example comment `(default 4)`; nix/hm-module.nix example `concurrency = 4;`, and its description lists `walk` among the accepted keys.
  files: crates/pin-toolkit/src/config/mod.rs, crates/pin-toolkit/src/show.rs, crates/pin-toolkit/src/cli.rs, crates/pin-toolkit/tests/cli.rs, crates/pin-toolkit/tests/config_layers.rs, README.md, nix/hm-module.nix · forbidden: other edits to hm-module.nix logic; any other concurrency semantics · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit && ! grep -rnE '\(default .?8.?\)' README.md crates/pin-toolkit/src` · depends: M1.T5
- [x] M1.T7: README for M1 (design §7). Usage: rewrite the PATHS paragraph (cwd walk; `--repo-root`; display relative to the cwd; files globs, ignore and .pin-toolkit.toml relative to the git root; stated explicitly) and add option rows `--repo-root` and `--no-gitignore`. Which files are pinned: walk start, the gitignore opt-out, the `.ignore` hatch and the ignored-directory edge. Configuration: `[walk] gitignore` in the repo and global examples; Environment row `PIN_TOOLKIT_GITIGNORE`. The global-file key lists: README:87 becomes "It takes `json`, `concurrency`, `walk` and `[hosts]` only;" and README:474-475 becomes "The file may set only the scalar keys `version`, `json` and `concurrency` and the `[walk]` and `[hosts]` tables". Aliases: "walks the current directory". Then run the gate.
  files: README.md · forbidden: spec edits (M6); renaming existing headings · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && bash scripts/check-readme-anchors.sh && grep -q -- '--repo-root' README.md && grep -q -- '--no-gitignore' README.md && grep -q 'PIN_TOOLKIT_GITIGNORE' README.md && grep -qF '`concurrency`, `walk` and `[hosts]` only' README.md && grep -qF 'the `[walk]` and `[hosts]` tables' README.md && bash scripts/gate.sh` · depends: M1.T6

## M2: image-paths core: ImagePath parser, Selection.image_paths, Plugin::scan_selected, gitlab-ci discover_with (~330 lines). (branch: milestone; depends: —)
Acceptance: `ImagePath::parse` accepts and rejects per design §4, with the reasons `empty path`, `empty segment`, `"*" must be a whole segment`, `whitespace in a key`; `*` matches exactly one key or index segment and a literal matches only a key; DynPlugin::plan hands the Selection to `scan_selected`, whose default delegates to `scan`; gitlab-ci pins `spec.inputs.image.default` (document 0) and `include.*.inputs.image` only when listed, as kind `image`; an image path matches only scalars that no built-in rule claims (image or services location, component, any key of an include mapping), so a built-in target keeps its kind and is never duplicated; `image` kind off drops them; with empty image_paths every existing test and snapshot is unchanged; the feature-matrix clippy is green; gate.sh green
- [x] M2.T1: API-shape RED (a compile error counts): pin-core plugin.rs unit tests `image_path_parse` (a table of valid paths and the 4 error reasons, exact texts) and, under `#[cfg(feature = "yaml")]`, `image_path_matches` (key, `*` on a key, `*` on an index, length mismatch, case-sensitive, literal "0" vs Index(0) = no match). GREEN: `PathPat { Key(String), Any }`, `ImagePath(Vec<PathPat>)` with `parse` (always compiled) and `matches(&[yaml::PathSeg])` (cfg yaml), `ImagePaths(Vec<ImagePath>)` with `parse_all`, `matches`, `is_empty` and Default; `Selection.image_paths: ImagePaths`, which `From<KindSet>` sets empty. The existing Selection literals get `image_paths: ImagePaths::default()`, a compile fix for the new field: crates/pin-toolkit/src/enable.rs:103, crates/pin-core/tests/run_pin_file.rs:437, crates/pin-gitlab-ci/tests/plugin.rs:420.
  files: crates/pin-core/src/plugin.rs, crates/pin-toolkit/src/enable.rs, crates/pin-core/tests/run_pin_file.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: depending on the yaml feature for `parse`; filling image_paths from config (M5b); a Default derive on Selection · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --features yaml --lib plugin:: && for f in "" oci gitlab yaml; do cargo clippy -p pin-core --no-default-features --features "$f" --all-targets -- -D warnings || exit 1; done && cargo build -p pin-toolkit` · depends: —
- [x] M2.T2: RED: a pin-core test with a fake plugin that overrides `scan_selected` and records `sel.image_paths`. `plan` passes the Selection through, and the existing Fake (no override) still gets `sel.kinds` via `scan`. Put it in plugin.rs tests or tests/run_pin_file.rs, next to the existing Fake. Stubs first: the trait method exists, but `plan` still calls `scan`. GREEN: the trait method `fn scan_selected(&self, path: &Path, text: &str, sel: &Selection) -> Result<Vec<Self::Target>, ScanError> { self.scan(path, text, &sel.kinds) }`, and `DynPlugin::plan` calls `self.scan_selected(path, text, sel)`. Planted: plan keeps calling scan -> the override test red.
  files: crates/pin-core/src/plugin.rs, crates/pin-core/tests/run_pin_file.rs · forbidden: changing `scan`'s signature or any existing scan impl · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features` · depends: M2.T1
- [x] M2.T3: RED: discover.rs unit tests. `image_paths_component_default`: doc 0 is `spec:\n  inputs:\n    image:\n      default: alpine:3.20`, then `---`, then a job with `image: busybox:1`. With `["spec.inputs.image.default"]` there are 2 Image targets, both kind "image"; with no paths, 1. `image_paths_include_inputs`: `include.*.inputs.image` on `include: [{component: …, inputs: {image: alpine:3.20}}]` gives 1 image target, and the component target is unchanged. `image_paths_keep_builtin_kind`: `*.services.*` on a job with `services: [postgres:16]` gives 1 target of kind "service". `image_paths_never_steal_include_ref`: `include.*.ref` on `include: [{project: g/p, ref: v1}]` gives 1 IncludeRef target and no image target. `image_paths_no_duplicate_builtin` (guard (green at RED): one scalar never yields 2 targets): `*.image` gives 1 target for a job image. `image_paths_mapping_is_not_a_target` (guard (green at RED)): a pattern on a mapping gives 0. Stubs first: `discover_with` ignores `extra`. GREEN: `discover_with(text, &ImagePaths)` adds a last branch `else if extra.matches(&s.path) { out.push(yaml_target(text, s, IMAGE, true)) }` after the image_kind, component and include-mapping branches of the `discover.rs:205-224` chain, so a built-in rule always claims first; `discover(text)` delegates with an empty set. Planted: (a) move the extra branch first -> image_paths_keep_builtin_kind and image_paths_never_steal_include_ref red; (b) push a second target for a matched built-in scalar -> image_paths_no_duplicate_builtin red; (c) match mappings too -> image_paths_mapping_is_not_a_target red.
  files: crates/pin-gitlab-ci/src/discover.rs · forbidden: changing built-in discovery; new target kinds · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-gitlab-ci --lib discover::` · depends: M2.T1
- [x] M2.T4: RED: tests/plugin.rs `scan_selected_pins_component_default`: plan with `Selection { image_paths: ["spec.inputs.image.default"], .. }` against the fakes (start_fakes as in the existing tests); the edited text holds `default: alpine:3.20@sha256:<fake digest>`, and the job image is pinned as before. `image_paths_respect_kind_off`: with kind image off, no edit. `image_paths_keep_service_kind_off`: with `*.services.*` listed and kind service off, the service is not edited. `no_image_paths_no_new_targets`: an empty selection leaves the spec header untouched. GREEN: `GitlabCi::scan_selected` overrides the default: `discover_with(text, &sel.image_paths)` filtered by `sel.kinds`. Then run the gate.
  files: crates/pin-gitlab-ci/src/lib.rs, crates/pin-gitlab-ci/tests/plugin.rs · forbidden: changing snapshots; README (M5b) · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-gitlab-ci --test plugin && bash scripts/gate.sh` · depends: M2.T2, M2.T3

## M3r: Credentials stay on their origin: one shared HTTP client builder with a redirect policy (registry and GitLab), tag-list paging on the base origin, no http token realm for an https registry (~330 lines, about half tests). (branch: milestone; depends: —)
Acceptance: the registry client follows a redirect only within the origin (scheme, host, port) or cross-origin for 301–303, at most 10 hops, never https -> http; the GitLab client follows same-origin redirects only; an unfollowed redirect reaches the existing status handling (`token endpoint returned 307 Temporary Redirect at {realm}`, `gitlab api: 302 Found`); a cross-origin 307 from the token endpoint and a cross-origin GitLab 302 never reach the second server, so PRIVATE-TOKEN never arrives there; list_tags fails with `{repo}: tag list next page is on another origin` instead of following; an https registry whose challenge names an http realm fails with `{host}: token realm is not https`; all existing tests pass unchanged; gate.sh green
- [x] M3r.T1: API-shape RED: net/http.rs unit tests `same_origin_table` (scheme, host and port must all match; `https://h` = `https://h:443`; `http://h:5000` ≠ `https://h:5000`) and `redirect_decision_table` over `follow(kind, prev, next, status, hops)`: Registry same origin 307 -> follow; Registry cross-origin 301, 302 and 303 -> follow; Registry cross-origin 307 and 308 -> stop; Registry `https://h:5000` -> `http://h:5000` with 302 -> stop; SameOrigin same origin 302 -> follow; SameOrigin cross-origin 301 -> stop; either kind at 10 hops -> stop. GREEN: new net.rs that so far holds only `#[cfg(any(feature = "oci", feature = "gitlab"))] pub(crate) mod http;` (M3a-1 fills it) and `pub mod net;` in lib.rs; net/http.rs with `enum Redirects { Registry, SameOrigin }`, `same_origin(&reqwest::Url, &reqwest::Url)`, `follow(..) -> bool` and `client(Redirects) -> Result<reqwest::Client, String>` (30 s timeout, `redirect::Policy::custom` that decides with `follow` from `previous().last()` and `previous().len()`, error text `http client: {e}`), all per design §3a. Planted: drop the https -> http rule -> redirect_decision_table red.
  files: crates/pin-core/src/net.rs (new), crates/pin-core/src/net/http.rs (new), crates/pin-core/src/lib.rs · forbidden: new crates; a method-dependent rule (the policy sees no method) · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib net:: && cargo clippy -p pin-core --no-default-features --all-targets -- -D warnings` · depends: —
- [x] M3r.T2: RED: new tests/redirects.rs (a `[[test]]` with required-features ["oci", "gitlab", "test-support"] in pin-core/Cargo.toml). Each test has its own MockServers A and B, and B mounts a catch-all `.expect(0)` where it must stay untouched. `token_redirect_307_cross_origin_not_followed`: A challenges with `Bearer realm="{A}/token",…`; `GET /token` answers 307 `Location: {B}/token`; err.to_string() == format!("unresolved: token endpoint returned 307 Temporary Redirect at {A}/token"). `gitlab_redirect_cross_origin_not_followed`: `GitLabClient::new(A, Some("glpat-SECRET-VALUE-R"), false)`; the tag endpoint answers 302 `Location: {B}{same path}`; the error contains `gitlab api: 302 Found`. `manifest_redirect_cross_origin_302_followed` (guard (green at RED)): A's manifest HEAD answers 302 to B, B answers 200 with a docker-content-digest header, and the digest resolves. `gitlab_redirect_same_origin_followed` (guard (green at RED)): 301 to another path on A, then 200, and the ref resolves. GREEN: `RegistryClient::try_new` builds its client with `net::http::client(Redirects::Registry)`, `GitLabClient::try_new` with `client(Redirects::SameOrigin)`. Planted: (a) `follow` also allows cross-origin 307/308 -> token_redirect_307_cross_origin_not_followed red; (b) GitLab built with `Redirects::Registry` -> gitlab_redirect_cross_origin_not_followed red; (c) the registry built with `Redirects::SameOrigin` -> manifest_redirect_cross_origin_302_followed red; (d) the GitLab policy refuses every redirect -> gitlab_redirect_same_origin_followed red.
  files: crates/pin-core/src/oci/registry.rs, crates/pin-core/src/gitlab.rs, crates/pin-core/tests/redirects.rs (new), crates/pin-core/Cargo.toml · forbidden: changing any error text; changing existing tests · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test redirects --test gitlab_client --test gitlab_hosts --test registry_hosts --test mock_registry` · depends: M3r.T1
- [x] M3r.T3: RED: tests/redirects.rs `list_tags_cross_origin_link_not_followed` (A's tags/list answers 200 `{"tags":["1"]}` with `Link: <{B}/v2/r/tags/list?last=1>; rel="next"`; B `.expect(0)`; err.to_string() == "unresolved: r: tag list next page is on another origin") and `list_tags_relative_link_followed` (guard (green at RED): a Hub-style `/v2/r/tags/list?last=1` link is still followed). net/http.rs unit `realm_allowed_table` (https request + https realm -> true; https request + http realm -> false; http request + http realm -> true; http request + https realm -> true; an unparseable realm -> true, so today's builder error stays). GREEN: list_tags parses base and next as `reqwest::Url` and returns `RegError::Unresolved("{repo}: tag list next page is on another origin")` unless `same_origin`; challenge_retry checks `realm_allowed(url, realm)` before cached_token and otherwise returns `RegError::Unresolved("{host}: token realm is not https")`. Planted: (a) drop the origin check -> list_tags_cross_origin_link_not_followed red; (b) `realm_allowed` always true -> realm_allowed_table red; (c) refuse relative links too -> list_tags_relative_link_followed red. Then run the gate.
  files: crates/pin-core/src/net/http.rs, crates/pin-core/src/oci/registry.rs, crates/pin-core/tests/redirects.rs · forbidden: echoing the Link URL or the realm in an error; changing existing tests · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test redirects --test registry_hosts --lib net:: && bash scripts/gate.sh` · depends: M3r.T2

## M3a-1: pin-core net core, pure part: RetryPolicy, retry_after, backoff, Clock/SystemClock/FakeClock, Trace, NetConfig, Cooldown (~300 lines, about half tests). (branch: milestone; depends: M3r)
Acceptance: retry_after passes its table (delta-seconds, IMF-fixdate, a past date = 0, garbage = None, a delta-seconds overflow = Duration::MAX, which is over any cap); backoff stays within [b/2, b) per retry and caps at 8 s; SystemClock jitter is in [0, 1); FakeClock records sleeps, advances now, and `set_now` sets it; Trace is off by default and never evaluates a line when off; NetConfig's Default and Debug are written by hand (Debug shows `Trace(on)` or `Trace(off)`); Cooldown keeps the later not_before per `host:port`, and a cooldown wait never exceeds the remaining budget; no Cargo.lock change; clippy feature matrix green; gate.sh green
- [x] M3a-1.T1: API-shape RED: net.rs unit tests `retry_after_parses` (delta-seconds "2" -> 2 s; IMF-fixdate T+3 s against now = T -> 3 s; a past date -> 0; "soon", "-1" and "" -> None; "99999999999999999999" (overflows u64) -> Some(Duration::MAX)) and `backoff_is_bounded` (j = 0 -> 0.5, 1, 2 s; j -> 1 -> < 1, 2, 4 s; the 8 s cap at retry 5). GREEN: `RetryPolicy` with Default (4, 30 s, 60 s, 1 s, 8 s), `retry_after(value, now)` and `backoff(policy, retry_no, jitter)` per design §3, always compiled. Planted: overflow -> None -> retry_after_parses red.
  files: crates/pin-core/src/net.rs · forbidden: new crates (httpdate as a direct dep); reading the process env · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib net::` · depends: —
- [x] M3a-1.T2: API-shape RED: net.rs unit tests `fake_clock_records_and_advances` (sleep 2 s -> slept == [2 s] and now == T+2 s; `set_now(T)` -> now == T; jitter() == 0.0), `system_jitter_in_unit_interval` (10 000 draws, each in [0, 1)), `trace_collects_in_order` (a collecting Trace keeps emission order; `Trace::default()` is off and its `emit` never calls the closure, so a counter stays 0), `net_config_default_and_debug` (Default: trace off and RetryPolicy::default(); the Debug text contains `Trace(off)`). GREEN: `Clock`, `SystemClock` (tokio::time::sleep; jitter = `(h >> 11) as f64 / (1u64 << 53) as f64`, h from a RandomState-hashed counter), `FakeClock` (`#[cfg(any(test, feature = "test-support"))]`: new, set_now, slept), `Trace` (to, is_on, emit), `NetConfig { trace, retry, clock }` with Default and Debug written by hand (a derive does not compile for `Arc<dyn Clock>`); tokio features ["sync", "time"] in pin-core/Cargo.toml. Planted: `Trace::emit` evaluates the closure when off -> trace_collects_in_order red.
  files: crates/pin-core/src/net.rs, crates/pin-core/Cargo.toml · forbidden: tokio "process"; fastrand or any new crate · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib net:: && git diff --quiet HEAD -- Cargo.lock` · depends: M3a-1.T1
- [x] M3a-1.T3: RED: net/http.rs unit tests `cooldown_keeps_max_and_counts_down` (note("h:443", T+5 s), then note("h:443", T+3 s): remaining at T == 5 s, at T+5 s == 0, and "other:443" at T == 0) and `cooldown_wait_capped_by_budget` (`cooldown_wait(5 s, waited 58 s, budget 60 s) == 2 s`; waited ≥ budget -> 0). GREEN: `pub(crate) struct Cooldown(HashMap<String, SystemTime>)` with `note` (keeps the max) and `remaining`, plus `cooldown_wait`, marked `// used from M3a-2`. Planted: `note` overwrites -> cooldown_keeps_max_and_counts_down red. Then run the gate.
  files: crates/pin-core/src/net/http.rs · forbidden: reqwest types in net.rs · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib net:: && bash scripts/gate.sh` · depends: M3a-1.T2

## M3a-2: Net::send: 429/503 retry and the per-host cooldown on every registry, token and Hub request (~380 lines, about half tests). (branch: milestone; depends: M3a-1)
Acceptance: digest, token, Basic, tag-list and Hub requests retry 429/503 per D64 (4 attempts, Retry-After ≤ 30 s honoured, longer gives up at once, backoff 0.5/1/2 s with jitter 0, 60 s budget) with FakeClock-recorded waits and no real sleep; after a 429 with Retry-After 5 on one host the next request to that `host:port` waits 5 s first, and other hosts do not wait; the final error texts are byte-identical to today; hub_api.rs::hub_429_error passes unchanged; gate.sh green
- [x] M3a-2.T1: RED: new tests/retry.rs (a `[[test]]` with required-features ["oci", "test-support"] in pin-core/Cargo.toml), wiremock + FakeClock + an `Instant` guard (< 1 s) in each test, all against `RegistryClient::new(..).with_net(cfg)`: `retry_429_then_200_registry` (slept == [500ms]), `retry_after_seconds_honoured` ([2s]), `retry_after_http_date_honoured` ([3s]), `retry_503_then_200`, `gives_up_after_4_attempts_with_existing_text` (`.expect(4)`, slept == [0.5, 1, 2] s, err.to_string() == the pre-change text `network error: 429 Too Many Requests at /v2/library/alpine/manifests/3.20`), `retry_after_over_cap_gives_up_at_once` (`.expect(1)`, slept empty), `budget_caps_total_wait` (budget 2 s -> 3 requests, [0.5, 1] s). Stubs first: `with_net` drops the config. GREEN: `Net { cfg, cooldown }` in net/http.rs with `new`, `trace` and `send` per design §3 steps 1 and 3–8 (step 2, the cooldown, follows in T3); `RegistryClient.net` plus `pub fn with_net(self, NetConfig) -> Self`; the digest HEAD, get_authed and retry_request send through `self.net.send(req)`. Planted: (a) ignore max_attempts (loop until the budget) -> gives_up_after_4_attempts_with_existing_text red; (b) SystemClock instead of the injected clock -> gives_up_after_4_attempts_with_existing_text red (slept empty, and the < 1 s guard fails after ≥ 3.5 s of real sleep).
  files: crates/pin-core/src/net/http.rs, crates/pin-core/src/oci/registry.rs, crates/pin-core/tests/retry.rs (new), crates/pin-core/Cargo.toml · forbidden: changing any error text; retrying statuses other than 429/503 or transport errors · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test retry --test mock_registry --test registry_hosts --test redirects` · depends: —
- [x] M3a-2.T2: RED: tests/retry.rs `token_endpoint_retry_429`, `hub_api_retry_429_then_200`, `basic_challenge_retry_429` (JFrog-style Basic challenge: the credentialed retry gets 429, then 200) and `list_tags_retry_429` (guard (green at RED): list_tags already sends through get_authed). GREEN: challenge_retry's Basic branch, tag_timestamps and fetch_token send through `self.net.send`; replace the "No retry on 429" sentence in the tag_timestamps doc. Planted: (a) leave fetch_token on `self.http` -> token_endpoint_retry_429 red; (b) put get_authed back on `self.http` -> list_tags_retry_429 red.
  files: crates/pin-core/src/oci/registry.rs, crates/pin-core/tests/retry.rs · forbidden: changing hub_api.rs; changing any error text · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test retry --test hub_api --test registry_hosts` · depends: M3a-2.T1
- [x] M3a-2.T3: RED: tests/retry.rs `cooldown_shared_per_host`, run sequentially (design §3): FakeClock at T; request A to host H answers 429 + `Retry-After: 5` once, then 200 -> slept == [5s]; `clock.set_now(T)`; request B to H -> slept == [5s, 5s]; request C to a second MockServer (another port) -> slept stays [5s, 5s]. GREEN: `Net.cooldown: Arc<std::sync::Mutex<Cooldown>>` keyed `host:port` (`port_or_known_default`); step 2 sleeps `cooldown_wait(remaining, waited, budget)` and adds it to `waited`; step 8 notes `now + w`; the guard is dropped before every `.await`; remove the `used from M3a-2` marks. Planted: skip the cooldown check -> cooldown_shared_per_host red (slept == [5s]). Then run the gate.
  files: crates/pin-core/src/net/http.rs, crates/pin-core/tests/retry.rs · forbidden: holding the cooldown guard across `.await`; setting a cooldown on a give-up · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test retry --test hub_api --test mock_registry --test registry_hosts --test redirects && ! grep -rn 'used from M3a-2' crates/pin-core/src && bash scripts/gate.sh` · depends: M3a-2.T2

## M3b: GitLab retry, HTTP/retry/cooldown debug lines, redact_url over reqwest::Url, ResolverEnv.net wiring, GitLab credential-source line (~320 lines). (branch: milestone; depends: M3a-2)
Acceptance: GitLab API 429/503 retry like the registry, and the final `gitlab api: rate limited (429), retry later` is unchanged; with a Trace on, each request emits `http {METHOD} {url} -> {code}` (with ` www-authenticate: …` on challenges) for the request URL before redirects, each retry `retry {host}: {code}, attempt n/4 in Xs (retry-after|backoff)`, each give-up `retry {host}: {code}, giving up (…)`, each cooldown wait `cooldown {host}: waiting Xs`, and each GitLab client build `creds gitlab {host}: …`; `{url}` drops userinfo and fragment and prints query values outside the allow-list as `REDACTED`; `{www}` maps control characters to `?` and is cut to at most 512 bytes on a char boundary; no Authorization, PRIVATE-TOKEN, JOB-TOKEN, credential or token-body value ever appears in a line; Ctx::oci() and Ctx::gitlab() use ResolverEnv.net; gate.sh green
- [x] M3b.T1: RED: gitlab_client.rs `gitlab_retry_429_then_200` (FakeClock; `.expect(2)`; resolves). The existing `http_429_unresolved` gets `.with_net(NetConfig { clock: FakeClock::new(UNIX_EPOCH), ..Default::default() })` with its assertion unchanged. Reason: under the default policy it would sleep 3.5 s for real. Stubs first: `GitLabClient::with_net` drops the config. GREEN: `GitLabClient.net` plus `with_net`; get_text sends through `self.net.send(req)`.
  files: crates/pin-core/src/gitlab.rs, crates/pin-core/tests/gitlab_client.rs · forbidden: changing gitlab error texts · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test gitlab_client --test redirects` · depends: —
- [x] M3b.T2: RED: tests/retry.rs `debug_lines_http_and_retry` with a collecting Trace; the lines are exactly the design §5 formats for a 401 -> token -> 429 -> 200 flow (http HEAD … -> 401 www-authenticate: Bearer realm="…"…, http GET {realm}?service=…&scope=… -> 200 with the scope form-urlencoded as reqwest sends it, `scope=repository%3Alibrary%2Falpine%3Apull`, retry 127.0.0.1:{port}: 429, attempt 2/4 in 0.5s (backoff), http HEAD … -> 200). `debug_cooldown_line`: the M3a-2.T3 flow with a collecting Trace emits `cooldown 127.0.0.1:{port}: waiting 5.0s` before request B. `debug_never_prints_credentials`: Basic creds `u` / `pw-SECRET-VALUE-1`, a token body `{"token":"tok-SECRET-VALUE-2"}`, a GitLab PRIVATE-TOKEN `glpat-SECRET-VALUE-3`; no line contains `SECRET-VALUE` or the base64 of `u:pw-SECRET-VALUE-1`. `transport_error_line_has_no_url_query`. net/http.rs units `redact_url_table` (over `reqwest::Url`: `https://u:p@h/x` -> `https://h/x`; `?service=a&scope=b` kept; `?token=x&page=2` -> `?token=REDACTED&page=2`; `#frag` dropped; `http://[::1]:5000/v2/` unchanged; the percent-encoded name `to%6Ben=x` -> `token=REDACTED`) and `www_sanitised` (`\r\n` -> `??`; 600 × `é` -> at most 512 bytes and still valid UTF-8). Stubs first: `redact_url` returns `url.to_string()`. GREEN: `redact_url(&reqwest::Url) -> String` and `sanitise_www` in net/http.rs per design §5 (`set_username("")`, `set_password(None)`, `set_fragment(None)`, the query rebuilt from `query_pairs()` against the allow-list); emit the lines in Net::send (`e.without_url()` for transport errors). Planted: (a) add the Authorization header value to the http line -> debug_never_prints_credentials red; (b) keep every query value -> redact_url_table red; (c) cut `{www}` at byte 512 without the boundary check -> www_sanitised red.
  files: crates/pin-core/src/net/http.rs, crates/pin-core/tests/retry.rs · forbidden: a hand-written URL parser; logging request headers or bodies; logging in any place other than Net::send and the creds sites · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test retry --lib net::` · depends: M3b.T1
- [x] M3b.T3: RED: run.rs unit tests: `resolver_env_net_default_is_off` (Trace off, RetryPolicy::default()); `ctx_clients_use_env_net` (a ResolverEnv with FakeClock and a collecting Trace; a GitLab 429 then 200 through Ctx::gitlab_resolve records a retry line; an OCI 429 through Ctx::oci_digest likewise); `gitlab_creds_line_per_auth` (4 cases: `creds gitlab {host}: GITLAB_TOKEN (PRIVATE-TOKEN)`, `CI_JOB_TOKEN (JOB-TOKEN)`, `[hosts] token-env binding (PRIVATE-TOKEN)`, `anonymous`). Stubs first: the field exists unwired. GREEN: `ResolverEnv.net: NetConfig` (Default; the `..Default::default()` literals still compile); `Ctx::oci()` and `Ctx::gitlab()` call `.with_net(self.env.net.clone())`; Ctx::gitlab emits the creds line once per host. Then run the gate.
  files: crates/pin-core/src/run.rs · forbidden: reading the process env; changing GitlabEnv::auth_for semantics · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib run:: && bash scripts/gate.sh` · depends: M3b.T2

## M4a-1: Credential sources, pure part: key normalisation, docker.io aliases, repository candidates, candidate files per tier, AuthFile parsing with the within-file host and repo-path steps (~340 lines, about half tests). (branch: milestone; depends: M3b)
Acceptance: normalise_key passes its table (keys with a scheme and `<docker alias>/v1/` with or without a scheme are host keys, other keys with `/` are repo-path keys, docker.io aliases fold to docker.io); the lookup host folds through the same alias function; the candidate files follow the tier order (T2 `$REGISTRY_AUTH_FILE`, then `$DOCKER_CONFIG/config.json`, and T3 `$XDG_RUNTIME_DIR/containers/auth.json`, then `$XDG_CONFIG_HOME/containers/auth.json` or else `~/.config/containers/auth.json`, then `~/.docker/config.json` only while DOCKER_CONFIG is unset); relative or empty location values are never candidates, and a relative DOCKER_CONFIG still hides `~/.docker`; the host step tries today's exact spellings in order, then other host keys sorted by raw key, and the first present entry decides; the repo-path step tries the longest path-segment prefix first and skips unusable entries; credHelpers keeps host keys only; a file that does not parse gives the fixed reason `invalid JSON`; gate.sh green
- [x] M4a-1.T1: API-shape RED: new oci/creds.rs unit tests `normalise_key_table` (`https://index.docker.io/v1/` -> Host docker.io; `index.docker.io/v1/` -> Host docker.io; `docker.io/v1` -> Host docker.io; `registry-1.docker.io` -> Host docker.io; `https://h/some/path` -> Host h; `http://h` -> Host h; `h` -> Host h; `h:5000` -> Host h:5000; `h/ns/repo/` -> Repo h/ns/repo; `index.docker.io/library/x` -> Repo docker.io/library/x; `localhost:5000/ns` -> Repo localhost:5000/ns), `canonical_host_table` (`index.docker.io`, `registry-1.docker.io` and `docker.io` -> `docker.io`; `ghcr.io` and `h:5000` unchanged) and `repo_candidates_longest_first` (h, a/b/c -> [h/a/b/c, h/a/b, h/a]; segment boundary: h/team is not a prefix of h/teamx/app). GREEN: `enum Key { Host(String), Repo(String) }`, `normalise_key(&str) -> Key`, `canonical_host(&str) -> &str` and `repo_candidates(host, repo) -> Vec<String>` per design §6.1, marked `// used from M4a-2`.
  files: crates/pin-core/src/oci/creds.rs (new), crates/pin-core/src/oci/mod.rs · forbidden: moving Creds, HostCreds or entry_to_creds out of registry.rs (keep the diff small) · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --features oci --lib oci::creds::` · depends: —
- [x] M4a-1.T2: RED: creds.rs `auth_file_candidates` tests over `CredLocations` literals (pure, no IO), each asserting the exact `(tier, label, path)` list: `t2_order_registry_auth_file_then_docker_config`, `t3_order_xdg_runtime_then_config_then_docker`, `xdg_config_home_replaces_dot_config`, `docker_config_hides_home_docker` (also when DOCKER_CONFIG is relative), `relative_locations_ignored` (relative REGISTRY_AUTH_FILE, DOCKER_CONFIG, XDG_RUNTIME_DIR and XDG_CONFIG_HOME are never candidates; a relative XDG_CONFIG_HOME falls back to `~/.config`, as the XDG spec says; without HOME there are no `~` files). Stubs first: an empty list. GREEN: in run.rs (always compiled, next to RegistryEnv) `pub struct CredLocations { registry_auth_file, docker_config, xdg_runtime_dir, xdg_config_home: Option<PathBuf>, path: Vec<PathBuf> }` with Default and no home field (ResolverEnv.home stays the one source); in creds.rs `auth_file_candidates(home: Option<&Path>, loc: &CredLocations) -> Vec<(Tier, String, PathBuf)>` per design §6.1. Planted: put `~/.docker` before the containers files -> t3_order_xdg_runtime_then_config_then_docker red.
  files: crates/pin-core/src/oci/creds.rs, crates/pin-core/src/run.rs · forbidden: reading files in this task; std::env reads · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --features oci --lib oci::creds::` · depends: M4a-1.T1
- [x] M4a-1.T3: RED: creds.rs AuthFile tests over JSON text (no files): `host_spelling_order_kept` (docker.io: key `docker.io` with user "last" and `https://index.docker.io/v1/` with user "first" -> first; host h with only `http://h` and `https://h/some/path` -> the `http://h` entry, the lower raw key), `host_step_first_present_decides` (an unusable exact spelling yields None, no fall-through: today's rule), `explicit_index_docker_io_uses_docker_io_entry` (lookup host `index.docker.io` finds `https://index.docker.io/v1/`), `repo_path_longest_prefix_wins` (H/a/b beats H/a beats H), `repo_path_segment_boundary`, `unusable_repo_entry_falls_through` (H/a/b unusable -> H/a, and H/a/b is reported for the debug line), `cred_helpers_host_keys_only` (`{"credHelpers":{"h":"x","h/ns":"y"}}` keeps h only), `invalid_json_reason_is_fixed` (`{not json SECRET-VALUE` -> Err("invalid JSON")). Stubs first. GREEN: `AuthFile { tier, label, entries: Vec<AuthEntry { raw, key, creds: Option<HostCreds> }>, cred_helpers: BTreeMap<String, String>, creds_store: Option<String> }` (entries in serde_json map order, which is sorted by raw key) with `parse(tier, label, text)`, `host_step(host)` and `repo_step(host, repo, &mut skipped)` per design §6.3; entry_to_creds stays in registry.rs as `pub(crate)`, unchanged. Planted: host step in raw-key order without the exact spellings first -> host_spelling_order_kept red. Then run the gate.
  files: crates/pin-core/src/oci/creds.rs, crates/pin-core/src/oci/registry.rs · forbidden: changing entry_to_creds semantics (M4b); changing existing registry.rs unit tests · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib oci:: && bash scripts/gate.sh` · depends: M4a-1.T2

## M4a-2: Creds::load over all tiers, the memoised (host, repository) lookup with its creds and none debug lines, ResolverEnv.cred_locations (~300 lines, about half tests). (branch: milestone; depends: M4a-1)
Acceptance: T1 env beats every file and applies to the docker.io aliases; the first yielding file wins (no merge); lookup is memoised per (host, repo) and emits exactly one `creds {host}/{repo}: …` line; missing, unreadable and invalid files are named in the none line with the fixed words `missing`, `unreadable` and `invalid JSON`; `Creds::load_from` (process env + `~/.docker`, test-support), `load_from_env` and `for_host` keep their meaning, so the existing registry.rs unit tests pass unchanged; ResolverEnv::from_vars fills cred_locations from DOCKER_CONFIG, REGISTRY_AUTH_FILE, XDG_RUNTIME_DIR, XDG_CONFIG_HOME and PATH (absolute entries only) without touching REGISTRY_VARS; gate.sh green
- [x] M4a-2.T1: RED: creds.rs tests over a fresh home (the existing fresh_home helper; design §6.6), each asserting `Found.source`: `t1_env_beats_files`, `t1_env_applies_to_docker_aliases` (DOCKERHUB_* for an `index.docker.io/...` lookup), `registry_auth_file_beats_docker_config`, `first_file_wins_no_merge`, `missing_and_invalid_files_listed_in_none` (the exact none line `creds h/r: none (searched: T1 env; T2 $REGISTRY_AUTH_FILE {p} (missing); T3 {q} (invalid JSON))`), `lookup_memoised_line_once` (4 sequential lookups of one (host, repo) -> 1 line). Stubs first: `lookup` returns None. GREEN: `Creds` gains `files: Arc<Vec<AuthFile>>`, `searched: Arc<Vec<String>>` and `memo: Arc<std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<Found>>>>>>`; `Creds::load(home, &CredLocations, env)`; `pub(crate) async fn lookup(&self, host, repo, &Trace) -> Option<Found>` (the cell is taken under the std Mutex, the guard dropped, then `get_or_init`; the line is emitted inside the init), marked `// used from M4a-3`; `Found { creds, source, id }`; `impl PartialEq for Creds` by hand (compares the T1 map and the files, ignores searched and memo, and a parsed file without auths, credHelpers or credsStore counts as absent), so `creds_none_is_default` and `creds_missing_home_malformed` stay unchanged; `load_from` keeps its process-env read (driver.rs relies on it). Planted: drop the memo -> lookup_memoised_line_once red.
  files: crates/pin-core/src/oci/creds.rs, crates/pin-core/src/oci/registry.rs · forbidden: running helpers (M4c-1, M4c-2); changing existing registry.rs unit tests; holding the memo guard across `.await` · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib oci::` · depends: —
- [x] M4a-2.T2: RED: run.rs unit test `from_vars_builds_cred_locations`: DOCKER_CONFIG, REGISTRY_AUTH_FILE, XDG_RUNTIME_DIR and XDG_CONFIG_HOME go into `ResolverEnv.cred_locations` (empty values dropped, relative ones kept for auth_file_candidates to judge); PATH keeps only its absolute entries; REGISTRY_VARS is unchanged; RegistryEnv Debug prints no value. The existing tests at run.rs:1031-1048 stay unchanged. Stubs first: `from_vars` leaves cred_locations default. GREEN: `CredLocations::from_vars(vars)`; `ResolverEnv.cred_locations`; `creds()` = `Creds::load(self.home.as_deref(), &self.cred_locations, |v| self.registry.get(v))`. Planted: keep relative PATH entries -> from_vars_builds_cred_locations red. Then run the gate.
  files: crates/pin-core/src/run.rs · forbidden: adding location vars to REGISTRY_VARS; std::env reads · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib run:: && bash scripts/gate.sh` · depends: M4a-2.T1

## M4a-3: (host, repository) lookups in the registry client, TokenKey with the credential identity, README tier table (~260 lines). (branch: milestone; depends: M4a-2)
Acceptance: the registry client looks credentials up by (host, repository) for Bearer and Basic challenges; per-repo credentials never share a Bearer token (TokenKey carries cred_id); a repo-path entry is never used for a sibling repository; users with only `~/.docker/config.json` see no change; README Per-host logins has the tier table; gate.sh green
- [x] M4a-3.T1: RED: registry_hosts.rs `per_repo_creds_never_share_a_token` (design §6.2: the same `scope="aws"` for both repos, the token mock keyed on the Basic header, `.expect(2)`), `basic_challenge_uses_repo_path_entry` (JFrog-style Basic challenge; the `H/docker-local` entry is sent for `H/docker-local/app`), `repo_path_entry_not_used_for_sibling_repo` (`H/other/app` gets the host entry, or none). GREEN: thread `repo` through challenge_retry, cached_token and fetch_token; use `self.creds.lookup(host, repo, self.net.trace())`; `TokenKey = [String; 5]` with cred_id ("anonymous" without credentials); remove the `used from M4a-3` marks. Planted: drop cred_id from TokenKey -> per_repo_creds_never_share_a_token red ("authentication failed").
  files: crates/pin-core/src/oci/registry.rs, crates/pin-core/src/oci/creds.rs, crates/pin-core/tests/registry_hosts.rs · forbidden: replaying a token to another host; changing existing registry_hosts tests · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test registry_hosts --test mock_registry --test redirects && ! grep -rn 'used from M4a-3' crates/pin-core/src` · depends: —
- [x] M4a-3.T2: README `### Per-host logins`: the tier table (design §6.1, with `$XDG_CONFIG_HOME`, and "a set DOCKER_CONFIG hides `~/.docker`, even a relative one"); the final within-file order (credHelpers[host] > repo-path auths > credsStore > host auths), with helper details deferred to M4c-2's paragraph; "first file wins, no cross-file merge"; `$REGISTRY_AUTH_FILE` does not hide the other files (a deviation from containers); the podman-before-docker note; "run with --debug". Then run the gate.
  files: README.md · forbidden: renaming the Per-host logins heading; spec edits · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && bash scripts/check-readme-anchors.sh && grep -q 'REGISTRY_AUTH_FILE' README.md && grep -q 'XDG_RUNTIME_DIR' README.md && grep -q 'XDG_CONFIG_HOME' README.md && bash scripts/gate.sh` · depends: M4a-3.T1

## M4b: identitytoken as an OAuth2 refresh token that takes precedence over auth (POST grant_type=refresh_token) (~200 lines). (branch: milestone; depends: M4a-3)
Acceptance: a non-empty config `identitytoken` yields `HostCreds::Refresh` (Debug redacted), also when the entry has `auth` or username+password as well (the `az acr login` entry); a Bearer challenge with Refresh credentials POSTs the form `grant_type=refresh_token&service=…&scope=…&client_id=pin-toolkit&refresh_token=…` to the realm and never GETs; the refresh token never reaches another host through a redirect; 401/403 give the existing `{host}: token denied — docker login {host}`; a Basic challenge with Refresh credentials gives the existing basic-login error; README GCP/ACR rows corrected; gate.sh green
- [x] M4b.T1: RED: registry.rs unit tests `acr_style_entry_uses_identitytoken` (the exact `az acr login` entry `{"auth":"MDAwMDAwMDAtMDAwMC0wMDAwLTAwMDAtMDAwMDAwMDAwMDAwOg==","identitytoken":"SECRET-VALUE-ACR"}`, i.e. user 00000000-0000-0000-0000-000000000000 with an empty password -> `Refresh { token: "SECRET-VALUE-ACR" }`) and `empty_identitytoken_ignored` (`auth` = base64 of `u:p` plus `"identitytoken": ""` -> Basic u/p). `creds_config_identitytoken` now expects Refresh (reason: it asserted the wrong semantics, D70). `creds_env_beats_config` stays unchanged (the env wins over its identitytoken). Stubs first: the variant `HostCreds::Refresh { token }` with redacting Debug, handled like Bearer at the existing match sites. GREEN: entry_to_creds checks a non-empty identitytoken first, then username+password, then auth. Planted: identitytoken checked after auth -> acr_style_entry_uses_identitytoken red.
  files: crates/pin-core/src/oci/registry.rs · forbidden: changing other existing tests · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib oci::` · depends: —
- [x] M4b.T2: RED: registry_hosts.rs: `gcp_identitytoken_flow` is rewritten as `identitytoken_refresh_flow` (reason: it asserted the wrong semantics, D70) with the az acr login entry: a POST matcher with `body_string_contains("grant_type=refresh_token")` and `body_string_contains("refresh_token=SECRET-VALUE-ACR")`, the GET token mock `.expect(0)`, and the digest resolves. New: `refresh_token_denied_text` (POST 401 -> the exact existing denied text) and `refresh_creds_on_basic_challenge`. tests/redirects.rs `refresh_token_not_sent_across_redirect` (guard (green at RED) through M3r's policy): a realm answering 307 to B leaves B untouched (`.expect(0)`), and a realm answering 302 to B never delivers a request whose body or query contains `refresh_token` to B (a custom matcher with `.expect(0)`, then a catch-all 404). GREEN: fetch_token POSTs `.form(&[...])` for Refresh; challenge_retry's Basic branch treats Refresh like Bearer (the existing error). Planted: (a) send Refresh as a GET Bearer -> identitytoken_refresh_flow red; (b) `Redirects::Token` allows cross-origin 307 (or fetch_token uses the `Redirects::Registry` client) -> refresh_token_not_sent_across_redirect red.
  files: crates/pin-core/src/oci/registry.rs, crates/pin-core/tests/registry_hosts.rs, crates/pin-core/tests/redirects.rs · forbidden: a GET fallback; logging the form body · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test registry_hosts --test redirects && cargo test -p pin-core --all-features --lib oci::` · depends: M4b.T1
- [x] M4b.T3: README Per-host logins: fix the GCP row (gcloud configures credHelpers -> docker-credential-gcloud, Basic `oauth2accesstoken`) and add an ACR row (`az acr login` writes identitytoken, used as an OAuth2 refresh token, and it beats the placeholder `auth` in the same entry). Then run the gate.
  files: README.md · forbidden: spec edits · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && ! grep -n 'identitytoken.*sent as.*Bearer' README.md && bash scripts/check-readme-anchors.sh && bash scripts/gate.sh` · depends: M4b.T2

## M4c-1: Credential-helper runner: name check, absolute-PATH program lookup, allow-listed environment, safe cwd, bounded run (~400 lines, about half tests). (branch: milestone; depends: M4b)
Acceptance: names outside `[A-Za-z0-9_.-]+` are rejected; the program lookup probes only absolute PATH dirs (never a relative or empty entry) and wants a regular file with an exec bit, checked with fs::metadata (symlinks followed); the child gets `get` as its only argument, the server on stdin, `env_clear()` plus the HelperEnv allow-list (PATH = the absolute dirs only, pin-toolkit's own credential variables never pass), current_dir = HOME when absolute or else `/`, and stderr = /dev/null; stdout is read on a thread, capped at 64 KiB, and never logged or echoed; the run ends at the timeout even while a grandchild holds stdout (recv_timeout, kill and wait the child, reader detached, grandchildren not killed: D72); every failure reason is one of the fixed texts of design §5; `<token>` maps to Refresh; gate.sh green
- [x] M4c-1.T1: API-shape RED: creds.rs unit tests `helper_name_valid` (ok: `desktop`, `ecr-login`, `a_b.c`; rejected: "", `../x`, `a/b`, `a b`, `$(x)`), `helper_program_probes_absolute_dirs_only` (dirs ["", "rel", "/abs/empty", "/abs/has"]; the `exists` closure records every probed path and answers true for "rel/docker-credential-x" and "/abs/has/docker-credential-x" -> "/abs/has/docker-credential-x", and every recorded probe is absolute), `server_for_host` (docker.io and its aliases -> `https://index.docker.io/v1/`; `h:5000` -> `h:5000`); run.rs unit tests `helper_env_allow_list` (from a vars map: keeps HOME, LANG, LC_ALL, XDG_RUNTIME_DIR, DBUS_SESSION_BUS_ADDRESS, GNUPGHOME, PASSWORD_STORE_DIR, AWS_PROFILE, CLOUDSDK_CONFIG, AZURE_CONFIG_DIR, https_proxy and SSL_CERT_FILE; drops GITLAB_TOKEN, CI_JOB_TOKEN, DOCKERHUB_USER, DOCKERHUB_TOKEN, GITHUB_TOKEN and FOO; PATH ":rel:/a:/b" -> "/a:/b"; Debug prints names only) and `helper_cwd_choice` (absolute HOME -> HOME; relative or no HOME -> "/"). GREEN: `valid_helper_name`, `helper_program(name, dirs, exists: impl Fn(&Path) -> bool) -> Option<PathBuf>` plus the production probe `is_exec_file` (fs::metadata), `server_for_host`; in run.rs `HelperEnv` (names and prefixes per design §6.5, Debug names only), `CredLocations.helper_env` filled by `CredLocations::from_vars`, and `helper_cwd(home)`; all marked `// used from M4c-2`.
  files: crates/pin-core/src/oci/creds.rs, crates/pin-core/src/run.rs · forbidden: Command with a shell; PATH lookup by the OS (always spawn by absolute path); symlink_metadata for the probe · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib oci::creds:: && cargo test -p pin-core --all-features --lib run::` · depends: —
- [x] M4c-1.T2: RED: `#[cfg(unix)]` creds.rs tests with `#!/bin/sh` helper scripts in a fresh dir under target/; the child's PATH is built from the test process's absolute PATH entries, so `cat`, `sleep` and `readlink` resolve in the Nix sandbox too. `run_helper_basic`, `run_helper_token_username_is_refresh`, `helper_env_is_allow_listed` (the vars hold AWS_PROFILE=p, FOO=bar and GITLAB_TOKEN=SECRET-VALUE-G; the script answers Username=`${AWS_PROFILE-unset}|${FOO-unset}|${GITLAB_TOKEN-unset}|${CARGO_MANIFEST_DIR-unset}`; the test first asserts that its own process has CARGO_MANIFEST_DIR; expect `p|unset|unset|unset`), `helper_cwd_is_home` (Username=$(pwd) == HOME; without HOME -> "/"), `helper_path_has_no_relative_entries` (PATH ":rel:<absolute tool dirs>"; HOME/rel/tool and HOME/tool are scripts that touch HOME/marker; the helper runs `tool` before answering; the marker stays absent) and `#[cfg(target_os = "linux")] helper_stderr_is_null` (Username=$(readlink /proc/self/fd/2) -> "/dev/null"). Stubs first: `run_helper` returns Err("stub"). GREEN: `run_helper_blocking(program, server, env, cwd, timeout)` building `Command::new(program).arg("get").env_clear().envs(env).current_dir(cwd)` with stdin piped (the server is written, then closed), stdout piped and `stderr(Stdio::null())`, 3 spawn retries on `ErrorKind::ExecutableFileBusy` (10 ms apart), stdout read to EOF, wait, then the JSON parse; the async `run_helper` runs it on a std::thread and returns over `tokio::sync::oneshot`. Planted: (a) drop env_clear -> helper_env_is_allow_listed red; (b) give the child the unfiltered PATH -> helper_path_has_no_relative_entries red; (c) drop current_dir -> helper_cwd_is_home red; (d) stderr inherited -> helper_stderr_is_null red.
  files: crates/pin-core/src/oci/creds.rs · forbidden: tokio::process; reading or logging helper stderr; returning stdout text in errors · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib oci::creds::` · depends: M4c-1.T1
- [x] M4c-1.T3: RED: unix creds.rs tests `helper_exit_1_is_reason_only` (stdout carries SECRET-VALUE; reason == `exit status 1`), `helper_not_found_reason` (exit 1 with stdout `credentials not found in native keychain` -> reason `not found`), `helper_timeout` (`sleep 5`, timeout 200 ms -> `timed out after 0.2s`, elapsed < 2 s although the forked `sleep` keeps stdout open), `helper_stdout_capped` (100 KiB -> `output over 64 KiB`), `helper_bad_output_reason_is_fixed` (`{"ServerURL":1,"Secret":"SECRET-VALUE"}`, `not json SECRET-VALUE`, `{"Username":"u"}` and `["SECRET-VALUE"]` -> exactly `output is not credentials JSON`) and `helper_empty_secret` (-> `empty Secret`). GREEN: the bounded run of design §6.5: the reader thread sends its capped result over `std::sync::mpsc`; the runner waits with `recv_timeout(deadline − now)` and never joins the reader; on timeout or cap overflow it kills and waits the child and detaches the reader; after EOF a try_wait loop runs until the deadline; the JSON is read as serde_json::Value with the fixed reasons; the async wrapper maps a dropped oneshot sender to `helper failed` and wraps the receive in `tokio::time::timeout(timeout + 1 s)`. Planted: (a) join the reader before returning -> helper_timeout red (about 5 s); (b) append serde's error text to the reason -> helper_bad_output_reason_is_fixed red; (c) treat every exit 1 as `exit status 1` -> helper_not_found_reason red. Then run the gate.
  files: crates/pin-core/src/oci/creds.rs · forbidden: joining the reader thread; libc or any new dependency (process-group kill is out, D72); returning stdout text in errors · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib oci::creds:: && bash scripts/gate.sh` · depends: M4c-1.T2

## M4c-2: Credential helpers in the lookup: credHelpers[host] and credsStore via docker-credential-<name> get, memoised per (helper, server) (~320 lines). (branch: milestone; depends: M4c-1)
Acceptance: the within-file order is credHelpers[host] > repo-path auths > credsStore > host auths, and a store miss falls through; a helper runs only after a challenge, once per (helper, server) per run, also under concurrency and across repositories of one host; the (host, repo) memo emits one creds line under concurrency too; stdin is the server (`https://index.docker.io/v1/` for docker.io); every failure is a debug line plus a fall-through; the runtime thread is never blocked; README says helpers are read and how they are isolated; gate.sh green
- [x] M4c-2.T1: RED: creds.rs lookup tests (unix): `credhelpers_beats_repo_path_auths`, `repo_path_auths_beats_credsstore`, `credsstore_miss_falls_through_to_host_auths`, `helper_runs_once_per_server` (credsStore; a counter file; lookups for 4 different repositories on one host, 2 sequential and 2 joined -> 1 run), `creds_line_once_under_concurrency` (2 joined lookups of one (host, repo) that reach a helper -> exactly 1 creds line), `helper_not_found_on_path_smoke` (PATH ":rel/bin:<absolute empty dir>"; trace has `not found on PATH (absolute directories only)`; a smoke test only: that relative dirs are never probed is proven by helper_program_probes_absolute_dirs_only), `helper_invalid_name_never_runs`, `helper_failure_output_not_logged` (trace lines contain no SECRET-VALUE); each asserts `Found.source` (e.g. `T3 {path} credsStore -> docker-credential-x`). GREEN: steps 1 and 3 in Creds::lookup; the per-(helper, server) memo `Arc<std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<HostCreds>>>>>>` (guard dropped before `.await`); the helper debug lines; `Creds::with_helper_timeout`. Planted: (a) helper memo keyed per (host, repo) -> helper_runs_once_per_server red; (b) the (host, repo) memo as check-then-insert without OnceCell -> creds_line_once_under_concurrency red.
  files: crates/pin-core/src/oci/creds.rs, crates/pin-core/src/oci/registry.rs · forbidden: running a helper outside a lookup (eagerly at load); helpers for unchallenged hosts · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --lib oci::` · depends: —
- [x] M4c-2.T2: RED: registry_hosts.rs `credsstore_helper_end_to_end` (unix: a Basic challenge; the helper's credentials are sent; the unchallenged host's helper never runs, checked with a marker file). GREEN: whatever wiring is missing; remove the `used from M4c-2` marks. README Per-host logins: the helper paragraph (absolute PATH dirs only, a reduced environment and HOME as cwd, 30 s, output never logged, grandchildren not killed on timeout, store-miss fall-through deviating from Docker); remove "Credential helpers (credsStore, credHelpers) are not read yet" and any "(coming in this release)" mark. Then run the gate.
  files: crates/pin-core/tests/registry_hosts.rs, crates/pin-core/src/oci/registry.rs, crates/pin-core/src/oci/creds.rs, crates/pin-core/src/run.rs, README.md · forbidden: spec edits · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-core --all-features --test registry_hosts && ! grep -rn 'used from M4c-2' crates/pin-core/src && ! grep -n 'are not read yet' README.md && bash scripts/gate.sh` · depends: M4c-2.T1

## M5b: Toolkit image-paths wiring: [plugins.gitlab-ci] image-paths, --image-path, config show, README recipe (~250 lines). (branch: milestone; depends: M1, M2)
Acceptance: the repo key `image-paths` and the repeatable `--image-path` (appended and de-duplicated) reach Selection.image_paths for gitlab-ci; an invalid path exits 2 with `invalid path "<p>": <reason>` in the repo-file error format, or with the origin --image-path; the global file rejects it (plugins table is repo-only, unchanged); config show prints `plugins.gitlab-ci.image-paths = [...]`; an end-to-end run pins a component default only when configured; README has the component recipe; gate.sh green
- [x] M5b.T1: RED: config tests. config_layers.rs `image_paths_repo_and_cli_append` (repo ["a.b"] plus `--image-path c.*` -> ["a.b", "c.*"]; repeating "a.b" is de-duplicated). `image_paths_invalid_is_fatal` (repo "a..b" -> Fatal containing `plugins.gitlab-ci.image-paths: invalid path "a..b": empty segment`; `--image-path 'im*ge'` -> the `"*" must be a whole segment` text). show: the `gitlab_ci_defaults()` helper in tests/cli.rs and the show.rs expectations gain `plugins.gitlab-ci.image-paths = []` after `ignore` (reason: a new key in config show). cli `cli_flags_map_to_layer` row. Stubs first: the new fields exist unwired. GREEN: `GitlabCiTable.image_paths` (kebab), `PluginLayer.image_paths` (concat plus de-dup, like ignore), cli `Opts.image_path: Vec<String>` (`--image-path`, global) into plugins["gitlab-ci"], validation via `pin_core::plugin::ImagePaths::parse_all` at load, and the show line.
  files: crates/pin-toolkit/src/config/mod.rs, crates/pin-toolkit/src/config/repo.rs, crates/pin-toolkit/src/cli.rs, crates/pin-toolkit/src/show.rs, crates/pin-toolkit/tests/config_layers.rs, crates/pin-toolkit/tests/cli.rs · forbidden: a global-file or env form; parsing paths in the toolkit (use pin-core's parser) · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --lib && cargo test -p pin-toolkit --test config_layers --test cli` · depends: —
- [ ] M5b.T2: RED: new tests/image_paths.rs (`#![cfg(feature = "gitlab-ci")]`, run_tuned with support::fakes): `component_default_pinned_via_repo_key` (templates/x.yml with a spec header plus a job; `.pin-toolkit.toml` files glob covering templates/ and `image-paths = ["spec.inputs.image.default"]` -> the default gets `@sha256:`, exit 0); `component_default_pinned_via_flag`; `component_default_untouched_by_default`; `image_path_invalid_exit_2`. GREEN: enable::selection fills `Selection.image_paths` from `eff.plugins["gitlab-ci"].image_paths`. Planted: leave image_paths empty in selection -> the first two tests red.
  files: crates/pin-toolkit/src/enable.rs, crates/pin-toolkit/tests/image_paths.rs (new) · forbidden: snapshot changes · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --test image_paths` · depends: M5b.T1
- [ ] M5b.T3: README: `### Pinning image inputs (image-paths)` under Plugin: gitlab-ci (the author recipe `spec.inputs.image.default`, the consumer recipe `include.*.inputs.image`, a warning against `spec.inputs.*.default`, "pinning a default changes it for every consumer", the syntax and `*` = one key or index segment, every YAML document, kind image, a built-in location keeps its own kind); the Configuration key row; the option row `--image-path <PATH>`. Then run the gate.
  files: README.md · forbidden: spec edits · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && grep -q 'image-paths' README.md && grep -q -- '--image-path' README.md && bash scripts/check-readme-anchors.sh && bash scripts/gate.sh` · depends: M5b.T2

## M5a: Toolkit --debug / PIN_TOOLKIT_DEBUG wiring (live stderr in the binary, collected in execute), end-to-end leak tests, README Debugging and Rate limits (~310 lines). (branch: milestone; depends: M5b, M4c-2)
Acceptance: `--debug` or `PIN_TOOLKIT_DEBUG=1|true` turn the lines on (prefix `pin-toolkit: debug: `); a bad PIN_TOOLKIT_DEBUG exits 2; no debug line appears without them; stdout is byte-identical with and without debug; with every credential source holding a SECRET-VALUE marker (env, config auth/password/identitytoken, the az acr login entry, helper Secret, token body, refresh-token form, GitLab tokens) nothing secret or base64-encoded reaches stdout or stderr, and helper stdout and stderr never appear; `main_with` streams lines live; README documents --debug, PIN_TOOLKIT_DEBUG, rate limits and the --concurrency hint; gate.sh green
- [ ] M5a.T1: RED: env.rs rows (`PIN_TOOLKIT_DEBUG` known; `maybe` -> the existing boolean error), a cli row (`--debug`), and new tests/debug.rs (`#![cfg(feature = "gitlab-ci")]`): `debug_off_by_default` (no `debug:` in stderr), `debug_flag_prints_http_lines` (a fake registry; stderr contains `pin-toolkit: debug: http HEAD`), `debug_env_equals_flag`, `debug_bad_env_exit_2`, `stdout_identical_with_debug`. Stubs first: `execute_with` ignores `debug`. GREEN: `Opts.debug`; DEBUG in KNOWN_VARS (not a Layer field and not in config show); `pub async fn execute_with(p, tune, debug: DebugOut) -> Output` with `enum DebugOut { Collect, Live }`; `execute = execute_with(.., Collect)`; collected lines go first in Output.stderr; `renv.net.trace` is set before `tune`; `main_with` uses Live (writes to io::stderr per line and ignores errors). Planted: lines on stdout -> stdout_identical_with_debug red.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/src/cli.rs, crates/pin-toolkit/src/config/env.rs, crates/pin-toolkit/tests/debug.rs (new) · forbidden: a config-file key for debug; printing debug to stdout; changing main.rs (main_with owns Live) · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --lib config:: && cargo test -p pin-toolkit --lib cli:: && cargo test -p pin-toolkit --test debug` · depends: —
- [ ] M5a.T2: RED: tests/debug.rs. `debug_leaks_no_secret` (design §5: GITLAB_TOKEN, CI_JOB_TOKEN, DOCKERHUB_USER/TOKEN, GITHUB_TOKEN, a bound GitLab token, config.json auth = base64 of `u:auth-SECRET-VALUE-9`, password, the az acr login entry with identitytoken `SECRET-VALUE-ACR` (its refresh POST), a credsStore helper Secret and token bodies, all marked SECRET-VALUE; a 401 -> token -> 429 -> 200 flow with FakeClock through tune; assert no `SECRET-VALUE` and no planted base64 in stdout or stderr, and stderr contains `http `, `retry `, `creds `). `helper_output_never_reaches_output` (unix: the helper prints `SECRET-VALUE-H` on stdout and `HELPER-STDERR-MARK` on stderr and exits 1; neither appears in Output; stderr contains `helper docker-credential-`). `cwd_helper_never_runs` (unix smoke: the helper only in the repo dir, PATH with an empty entry; marker absent; in-process the OS cwd is the crate dir, so this cannot catch probing of the OS cwd, which helper_program_probes_absolute_dirs_only covers). These are expected to pass at once if M3r–M4c-2 hold, so the RED is the plant: log `Found.creds` Debug with redaction removed -> debug_leaks_no_secret red. GREEN: fix whatever leaks.
  files: crates/pin-toolkit/tests/debug.rs · forbidden: weakening a marker check; touching pin-core except to fix a found leak (report it) · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && cargo test -p pin-toolkit --test debug --test cli --test credentials` · depends: M5a.T1
- [ ] M5a.T3: README: `## Debugging (--debug)` (the line kinds with one example each, what is never printed, the http line shows the request URL before redirects, live on stderr, stdout unchanged); `### Rate limits` (D64 numbers, final error unchanged, the worst-case wait, lower --concurrency for strict registries); option row `--debug`; Environment row `PIN_TOOLKIT_DEBUG`. Then run the gate.
  files: README.md · forbidden: spec edits · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && grep -q 'PIN_TOOLKIT_DEBUG' README.md && grep -q -- '--debug' README.md && bash scripts/check-readme-anchors.sh && bash scripts/gate.sh` · depends: M5a.T2

## M6: Close-out: README Home Manager minimal example and "Usage in a repo", spec §6.3/§6.6/§6.7/§7/§14, decisions D62–D72, §14.1 carry-overs (~270 lines). (branch: milestone; depends: M5a)
Acceptance: README Install starts with the minimal Home Manager example (`programs.pin-toolkit.enable = true;`, settings optional), and a `## Usage in a repo` quick start follows Install; the spec states the D62 rule explicitly (display relative to the cwd, globs, ignore and config relative to the git root), plus the schema (`[walk]`, `image-paths`, concurrency 4, env GITIGNORE/DEBUG), the credential tier table, the redirect and origin rules, helper hardening, the token key and the debug allow-list; §12 has D62–D72 with the texts from design §9; §14.1 has the design §10 items; §14 marks Hub rate-limit handling done; anchors check and gate.sh green
- [ ] M6.T1: README: the minimal HM example first, then the existing full one ("settings are optional"); `## Usage in a repo` (cd + `pin-toolkit --dry-run`; `pin-toolkit` + git diff; CI `pin-toolkit --check`; optional .pin-toolkit.toml with files, ignore and image-paths; `--debug` when a login fails).
  files: README.md · forbidden: changing the HM module · check: `grep -q 'programs.pin-toolkit.enable = true;' README.md && grep -q '^## Usage in a repo' README.md && bash scripts/check-readme-anchors.sh` · depends: —
- [ ] M6.T2: Spec: §6.3 as built (walk start, --repo-root, gitignore opt-out, the ignored-directory edge, the D62 rule in words); the §6.6 options list (+ --repo-root, --no-gitignore, --image-path, --debug); §6.7 (credential lookups and helper results memoised per run; per-host cooldown); §7.1 schema and env list; §7.2 secrets row -> the tier table; §7.3 (redirect and origin rules, helper isolation, token key, debug allow-list); §14 Hub rate-limit item -> done (D64); §12 rows D62–D72 copied from design §9; §14.1 items from design §10. Then run the gate.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md · forbidden: renumbering existing D-rows; editing rows ≤ D61 · check: `export CARGO_HOME="$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home" PATH="/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH" && [ "$(grep -cE '^\| D(6[2-9]|7[0-2]) \|' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md)" = 11 ] && grep -q 'REGISTRY_AUTH_FILE' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && bash scripts/gate.sh` · depends: M6.T1

Manual (coverage gap, design §11): real credential helpers (desktop, pass, secretservice, gcloud, ecr-login) under the HelperEnv allow-list (a missing variable shows as `exit status 1` in `--debug`), keychain prompts, a real ACR refresh token, real Hub and ECR-public rate limits, the https -> http redirect refusal and the https-only realm against a real TLS registry (wiremock is http-only, so these two are covered by unit tables), and the binary's live debug order on a TTY. The owner runs `pin-toolkit --debug --dry-run` once in his Artifactory repo after the release and expects a `creds …: T3 …/.docker/config.json …` line. If `/bin/sh` is missing in the Nix sandbox, the helper-script tests show red in the M6-era nextest check; main then decides on a named skip.

<details><summary>skeleton</summary>

```json
{
  "invariants": [
    "Cargo env for every check: `export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\"` (this is the main checkout's cache, which worktrees share). The last task of every milestone also runs `bash scripts/gate.sh`",
    "RED first: before any production code, each task's new tests are seen failing on an assertion. A task that introduces new symbols first adds compiling stubs (new fields unwired, new functions returning a wrong value such as `None`, empty, `false` or `Err(\"stub\")`), so its RED is an assertion failure. Only tasks marked \"API-shape\" may count a compile error as RED. A test marked \"guard (green at RED)\" pins behaviour that already holds: it passes from the start, and its planted violation is its red. Note \"red seen: <test>: <failure>\" in the commit body",
    "Every new check gets the planted violation listed in its task. It must be seen red once and then reverted. Note \"planted: <what> -> red seen\" in the commit body",
    "Existing tests stay unchanged except where a task names the test and the reason. Insta snapshots stay unchanged (INSTA_UPDATE=no). stdout, JSON report v1 and the exit-code table stay unchanged (new usage errors exit 2)",
    "pin-core never reads the process environment. Every new env input (DOCKER_CONFIG, REGISTRY_AUTH_FILE, XDG_RUNTIME_DIR, XDG_CONFIG_HOME, PATH, the credential-helper environment, PIN_TOOLKIT_GITIGNORE, PIN_TOOLKIT_DEBUG) enters through Process.env, then config::env or ResolverEnv::from_vars. The existing test-support readers `Creds::load_from` and `ResolverEnv::from_process` stay as they are. A credential-helper child gets `env_clear()` plus the allow-listed HelperEnv, never the inherited process env",
    "No new crates, no new direct dependencies and no new Cargo.lock packages (libc is not added, so helper grandchildren are not killed: D72). The only manifest feature change is tokio \"time\" on pin-core (M3a-1). tokio \"process\" is forbidden",
    "Credentials stay on their origin (D71, revised after the M3r security review): no request with a body and no token-endpoint request follows a cross-origin 307/308 (bodiless registry requests may, with Authorization stripped), the GitLab client follows same-origin redirects only (plus the same-host http -> https upgrade), no client follows https -> http or more than 10 redirects or sends a Referer, a 401 challenge from another origin than the request is refused, tag-list paging never leaves the base origin, and an https registry never gets an http token realm",
    "No secret value in stdout, stderr, debug lines or error texts. Leak tests plant `SECRET-VALUE` markers. Debug lines are built only from the allow-listed fields (design §5). Failure reasons are fixed texts: no serde, io or helper output inside a reason",
    "No real sleeps in tests: every test that can retry injects FakeClock (NetConfig.clock) and finishes in < 1 s. The helper timeout test may wait up to its 200 ms timeout",
    "Never hold a std `Mutex` guard across `.await` (the current-thread runtime deadlocks). clippy `await_holding_lock` runs in the gate",
    "Tests write only under target/ (CARGO_TARGET_TMPDIR, or the existing repo()/tmp()/fresh_home helpers), never under crates/",
    "The spec docs/superpowers/specs/2026-11-09-pin-toolkit-design.md is edited only in M6. The milestone that changes a behaviour edits its README section and keeps existing anchors (scripts/check-readme-anchors.sh)",
    "Each milestone diff stays reviewable (target <= 400 changed lines). A task with more than ~50 lines of production change is split. An item first used by a later milestone carries `#[cfg_attr(not(test), allow(dead_code))] // used from <milestone>`, and that milestone removes the mark (its check greps for it)",
    "Review required (security, t2) before accepting M3r, M3a-1, M3a-2, M3b, M4a-1, M4a-2, M4a-3, M4b, M4c-1, M4c-2 and M5a (redirects, retry on every authenticated request, debug output, credential selection, refresh-token body, helper execution, leak tests)"
  ],
  "milestones": [
    {
      "acceptance": [
        "from a subdirectory without PATHS only that subtree is walked, with display paths relative to the cwd and `rel` (globs, ignore) relative to the git root",
        "`--repo-root` walks the git root",
        "`--repo-root <PATH>` exits 2 with `pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)`",
        "`[walk] gitignore = false` (global or repo file), `PIN_TOOLKIT_GITIGNORE=false` and `--no-gitignore` walk git-ignored files while `.ignore` entries stay hidden",
        "`[walk] other = 1` is rejected (deny unknown keys)",
        "config show prints `walk.gitignore = true  # default` and `concurrency = 4  # default`, and with `--no-gitignore` and `--origin` it prints `walk.gitignore = false  # cli`",
        "README Usage, Which files are pinned, Configuration and both global-file key lists describe all of it",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [],
      "goal": "Toolkit walk scope (cwd default, --repo-root), .gitignore opt-out ([walk] gitignore, PIN_TOOLKIT_GITIGNORE, --no-gitignore), default concurrency 4 (~390 lines).",
      "id": "M1",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --lib walk::",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-toolkit/src/walk.rs",
            "crates/pin-toolkit/src/lib.rs"
          ],
          "forbidden": [
            "changing the display or rel rules",
            "changing any other existing walk test",
            "touching config or cli"
          ],
          "goal": "API-shape RED: walk.rs unit tests `default_walk_is_cwd`: tree() fixture, cwd = root/ci, `WalkOpts::default()`; displays == [\".gitlab-ci.yml\"], rels == [Some(\"ci/.gitlab-ci.yml\")]. `repo_root_walks_root`: cwd = root/ci, from_root: true; it lists the same 3 files as root_walk_respects_gitignore_and_hidden. Change only the call in `display_relative_to_cwd` to `WalkOpts { from_root: true, ..WalkOpts::default() }`, keeping its assertions (reason: it now pins --repo-root, design §1). GREEN: add `pub struct WalkOpts { pub from_root: bool, pub gitignore: bool }` with Default (false, true) and the signature `inputs(cwd, root, paths, opts)` / `inputs_with(.., opts, exists)`. The walk starts at root when from_root, else at cwd. Every other caller passes `WalkOpts::default()`, including lib.rs. Planted: start the walk at root unconditionally -> default_walk_is_cwd red.",
          "id": "M1.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --test walk_scope && cargo test -p pin-toolkit --lib cli::",
          "create": [
            "crates/pin-toolkit/tests/walk_scope.rs"
          ],
          "dependsOn": [
            "M1.T1"
          ],
          "files": [
            "crates/pin-toolkit/tests/walk_scope.rs",
            "crates/pin-toolkit/src/cli.rs",
            "crates/pin-toolkit/src/lib.rs"
          ],
          "forbidden": [
            "a config or env twin for --repo-root (CLI only, D62)",
            "applying --repo-root to explicit PATHS"
          ],
          "goal": "RED: new tests/walk_scope.rs (`#![cfg(feature = \"gitlab-ci\")]`, `mod support;`). Fixture: repo() with root/.gitlab-ci.yml and root/ci/.gitlab-ci.yml, each `image: alpine:3.20`, resolved through support::fakes and a wiremock registry as in tests/run.rs. Tests: `subdir_run_walks_only_the_subdir` (guard (green at RED): M1.T1 already walks the cwd; cwd ci, `--dry-run`: the report names `.gitlab-ci.yml` and no `../`); `repo_root_flag_walks_the_repo` (cwd ci, `--repo-root --dry-run`: both files, shown as `../.gitlab-ci.yml` and `.gitlab-ci.yml`); `repo_root_with_paths_is_usage_error` (exit 2, stderr == \"pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)\\n\", stdout empty). GREEN: cli.rs `Opts.repo_root: bool` (`#[arg(long, global = true)]`, help \"Walk from the git root instead of the current directory (no PATHS)\"). In lib.rs::run_mode, raise the usage error before walk::inputs and pass `WalkOpts { from_root: cli.opts.repo_root, gitignore: true }`. Planted: (a) ignore the flag -> repo_root_flag_walks_the_repo red; (b) lib.rs passes `from_root: true` always -> subdir_run_walks_only_the_subdir red.",
          "id": "M1.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --lib walk::",
          "create": [],
          "dependsOn": [
            "M1.T1"
          ],
          "files": [
            "crates/pin-toolkit/src/walk.rs"
          ],
          "forbidden": [
            "disabling .ignore files",
            "following symlinks"
          ],
          "goal": "RED: walk.rs unit tests `no_gitignore_lists_ignored_files`: tree() has `.gitignore` = \"ignored/\"; with `WalkOpts { from_root: true, gitignore: false }` the `ignored/` CI file is listed. `dot_ignore_still_hides_without_gitignore` (guard (green at RED): `.ignore` is honoured today): a `.ignore` with \"hidden.yml\"; with gitignore false, hidden.yml is still absent. GREEN: `walk(dir, gitignore)` applies `WalkBuilder::git_ignore(g).git_global(g).git_exclude(g)`; `.ignore(true)`, hidden(false) and the .git filter stay unchanged; explicit directory PATHS use the same flag. Planted: (a) drop git_exclude/git_ignore(g) (constant true) -> no_gitignore_lists_ignored_files red; (b) `.ignore(g)` instead of `.ignore(true)` -> dot_ignore_still_hides_without_gitignore red.",
          "id": "M1.T3"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --lib && cargo test -p pin-toolkit --test config_layers",
          "create": [],
          "dependsOn": [
            "M1.T2",
            "M1.T3"
          ],
          "files": [
            "crates/pin-toolkit/src/config/mod.rs",
            "crates/pin-toolkit/src/config/env.rs",
            "crates/pin-toolkit/src/config/repo.rs",
            "crates/pin-toolkit/src/config/global.rs",
            "crates/pin-toolkit/src/cli.rs",
            "crates/pin-toolkit/src/lib.rs",
            "crates/pin-toolkit/tests/config_layers.rs"
          ],
          "forbidden": [
            "a positive --gitignore twin (T-D8)",
            "adding walk to GLOBAL_ONLY",
            "changing existing rows of the field tables"
          ],
          "goal": "RED, config layer for gitignore. Add rows to config/mod.rs `fields()`/fold tests (gitignore folds last-wins, default true), to env.rs `env_vars_map_to_fields` (PIN_TOOLKIT_GITIGNORE=false -> Some(false)) and `env_rejects_bad_values` (PIN_TOOLKIT_GITIGNORE=maybe -> the existing boolean error), and to cli.rs `cli_flags_map_to_layer` (`--no-gitignore` -> Some(false)). In tests/config_layers.rs add `walk_gitignore_layers`: global `[walk] gitignore=false` -> false; repo true over global -> true; env false over repo -> false; `--no-gitignore` -> false; `[walk] other = 1` in the repo file -> the existing unknown-field Fatal. Stubs first: the new fields exist unwired. GREEN: `Layer.gitignore: Option<bool>`; `Effective.gitignore: bool` (default true); `WalkTable { gitignore: Option<bool> }` with deny_unknown_fields as `walk` in RepoFile and GlobalFile; env const GITIGNORE added to KNOWN_VARS (array length +1); cli `--no-gitignore` (`#[arg(long, global = true)]`) -> Some(false); lib.rs passes `eff.gitignore` into WalkOpts. Planted: drop the env mapping -> env_vars_map_to_fields red.",
          "id": "M1.T4"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --lib show:: && cargo test -p pin-toolkit --test cli --test walk_scope",
          "create": [],
          "dependsOn": [
            "M1.T4"
          ],
          "files": [
            "crates/pin-toolkit/src/show.rs",
            "crates/pin-toolkit/tests/cli.rs",
            "crates/pin-toolkit/tests/walk_scope.rs"
          ],
          "forbidden": [
            "changing any other config show line"
          ],
          "goal": "RED: config show gets the line `walk.gitignore = true  # default` (with origins `# global` / `# repo` / `# env` / `# cli` as for other scalars). Update the exact-text expectations in show.rs tests and in tests/cli.rs `config_show_prints_defaults` (reason: a new key in config show, design §2). New in tests/cli.rs: `config_show_origin_walk_gitignore` (`pin-toolkit --no-gitignore config show --origin` prints the line `walk.gitignore = false  # cli`). In tests/walk_scope.rs add `no_gitignore_flag_walks_ignored` (a .gitignore'd CI file is resolved only with `--no-gitignore`) and `repo_config_gitignore_false` (the same via `[walk] gitignore = false` in .pin-toolkit.toml). GREEN: show.rs renders the line next to `concurrency`. Planted: render the line without the origin -> config_show_origin_walk_gitignore red.",
          "id": "M1.T5"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit && ! grep -rnE '\\(default .?8.?\\)' README.md crates/pin-toolkit/src",
          "create": [],
          "dependsOn": [
            "M1.T5"
          ],
          "files": [
            "crates/pin-toolkit/src/config/mod.rs",
            "crates/pin-toolkit/src/show.rs",
            "crates/pin-toolkit/src/cli.rs",
            "crates/pin-toolkit/tests/cli.rs",
            "crates/pin-toolkit/tests/config_layers.rs",
            "README.md",
            "nix/hm-module.nix"
          ],
          "forbidden": [
            "other edits to hm-module.nix logic",
            "any other concurrency semantics"
          ],
          "goal": "RED: change the expectations that pin the default 8 to 4: config/mod.rs:594 (`d.concurrency == 4`), show.rs:279 and :571, tests/cli.rs:173, and tests/config_layers.rs:424, :480, :532, :533 and :534. Reason: owner decision D64. See them red. GREEN: `DEFAULT_CONCURRENCY = 4`; the cli.rs doc comment becomes \"(default 4)\"; README :225 `--concurrency` row (default `4`) and :481 the global example comment `(default 4)`; nix/hm-module.nix example `concurrency = 4;`, and its description lists `walk` among the accepted keys.",
          "id": "M1.T6"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && bash scripts/check-readme-anchors.sh && grep -q -- '--repo-root' README.md && grep -q -- '--no-gitignore' README.md && grep -q 'PIN_TOOLKIT_GITIGNORE' README.md && grep -qF '`concurrency`, `walk` and `[hosts]` only' README.md && grep -qF 'the `[walk]` and `[hosts]` tables' README.md && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M1.T6"
          ],
          "files": [
            "README.md"
          ],
          "forbidden": [
            "spec edits (M6)",
            "renaming existing headings"
          ],
          "goal": "README for M1 (design §7). Usage: rewrite the PATHS paragraph (cwd walk; `--repo-root`; display relative to the cwd; files globs, ignore and .pin-toolkit.toml relative to the git root; stated explicitly) and add option rows `--repo-root` and `--no-gitignore`. Which files are pinned: walk start, the gitignore opt-out, the `.ignore` hatch and the ignored-directory edge. Configuration: `[walk] gitignore` in the repo and global examples; Environment row `PIN_TOOLKIT_GITIGNORE`. The global-file key lists: README:87 becomes \"It takes `json`, `concurrency`, `walk` and `[hosts]` only;\" and README:474-475 becomes \"The file may set only the scalar keys `version`, `json` and `concurrency` and the `[walk]` and `[hosts]` tables\". Aliases: \"walks the current directory\". Then run the gate.",
          "id": "M1.T7"
        }
      ]
    },
    {
      "acceptance": [
        "`ImagePath::parse` accepts and rejects per design §4, with the reasons `empty path`, `empty segment`, `\"*\" must be a whole segment`, `whitespace in a key`",
        "`*` matches exactly one key or index segment and a literal matches only a key",
        "DynPlugin::plan hands the Selection to `scan_selected`, whose default delegates to `scan`",
        "gitlab-ci pins `spec.inputs.image.default` (document 0) and `include.*.inputs.image` only when listed, as kind `image`",
        "an image path matches only scalars that no built-in rule claims (image or services location, component, any key of an include mapping), so a built-in target keeps its kind and is never duplicated",
        "`image` kind off drops them",
        "with empty image_paths every existing test and snapshot is unchanged",
        "the feature-matrix clippy is green",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [],
      "goal": "image-paths core: ImagePath parser, Selection.image_paths, Plugin::scan_selected, gitlab-ci discover_with (~330 lines).",
      "id": "M2",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --features yaml --lib plugin:: && for f in \"\" oci gitlab yaml; do cargo clippy -p pin-core --no-default-features --features \"$f\" --all-targets -- -D warnings || exit 1; done && cargo build -p pin-toolkit",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/plugin.rs",
            "crates/pin-toolkit/src/enable.rs",
            "crates/pin-core/tests/run_pin_file.rs",
            "crates/pin-gitlab-ci/tests/plugin.rs"
          ],
          "forbidden": [
            "depending on the yaml feature for `parse`",
            "filling image_paths from config (M5b)",
            "a Default derive on Selection"
          ],
          "goal": "API-shape RED (a compile error counts): pin-core plugin.rs unit tests `image_path_parse` (a table of valid paths and the 4 error reasons, exact texts) and, under `#[cfg(feature = \"yaml\")]`, `image_path_matches` (key, `*` on a key, `*` on an index, length mismatch, case-sensitive, literal \"0\" vs Index(0) = no match). GREEN: `PathPat { Key(String), Any }`, `ImagePath(Vec<PathPat>)` with `parse` (always compiled) and `matches(&[yaml::PathSeg])` (cfg yaml), `ImagePaths(Vec<ImagePath>)` with `parse_all`, `matches`, `is_empty` and Default; `Selection.image_paths: ImagePaths`, which `From<KindSet>` sets empty. The existing Selection literals get `image_paths: ImagePaths::default()`, a compile fix for the new field: crates/pin-toolkit/src/enable.rs:103, crates/pin-core/tests/run_pin_file.rs:437, crates/pin-gitlab-ci/tests/plugin.rs:420.",
          "id": "M2.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features",
          "create": [],
          "dependsOn": [
            "M2.T1"
          ],
          "files": [
            "crates/pin-core/src/plugin.rs",
            "crates/pin-core/tests/run_pin_file.rs"
          ],
          "forbidden": [
            "changing `scan`'s signature or any existing scan impl"
          ],
          "goal": "RED: a pin-core test with a fake plugin that overrides `scan_selected` and records `sel.image_paths`. `plan` passes the Selection through, and the existing Fake (no override) still gets `sel.kinds` via `scan`. Put it in plugin.rs tests or tests/run_pin_file.rs, next to the existing Fake. Stubs first: the trait method exists, but `plan` still calls `scan`. GREEN: the trait method `fn scan_selected(&self, path: &Path, text: &str, sel: &Selection) -> Result<Vec<Self::Target>, ScanError> { self.scan(path, text, &sel.kinds) }`, and `DynPlugin::plan` calls `self.scan_selected(path, text, sel)`. Planted: plan keeps calling scan -> the override test red.",
          "id": "M2.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-gitlab-ci --lib discover::",
          "create": [],
          "dependsOn": [
            "M2.T1"
          ],
          "files": [
            "crates/pin-gitlab-ci/src/discover.rs"
          ],
          "forbidden": [
            "changing built-in discovery",
            "new target kinds"
          ],
          "goal": "RED: discover.rs unit tests. `image_paths_component_default`: doc 0 is `spec:\\n  inputs:\\n    image:\\n      default: alpine:3.20`, then `---`, then a job with `image: busybox:1`. With `[\"spec.inputs.image.default\"]` there are 2 Image targets, both kind \"image\"; with no paths, 1. `image_paths_include_inputs`: `include.*.inputs.image` on `include: [{component: …, inputs: {image: alpine:3.20}}]` gives 1 image target, and the component target is unchanged. `image_paths_keep_builtin_kind`: `*.services.*` on a job with `services: [postgres:16]` gives 1 target of kind \"service\". `image_paths_never_steal_include_ref`: `include.*.ref` on `include: [{project: g/p, ref: v1}]` gives 1 IncludeRef target and no image target. `image_paths_no_duplicate_builtin` (guard (green at RED): one scalar never yields 2 targets): `*.image` gives 1 target for a job image. `image_paths_mapping_is_not_a_target` (guard (green at RED)): a pattern on a mapping gives 0. Stubs first: `discover_with` ignores `extra`. GREEN: `discover_with(text, &ImagePaths)` adds a last branch `else if extra.matches(&s.path) { out.push(yaml_target(text, s, IMAGE, true)) }` after the image_kind, component and include-mapping branches of the `discover.rs:205-224` chain, so a built-in rule always claims first; `discover(text)` delegates with an empty set. Planted: (a) move the extra branch first -> image_paths_keep_builtin_kind and image_paths_never_steal_include_ref red; (b) push a second target for a matched built-in scalar -> image_paths_no_duplicate_builtin red; (c) match mappings too -> image_paths_mapping_is_not_a_target red.",
          "id": "M2.T3"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-gitlab-ci --test plugin && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M2.T2",
            "M2.T3"
          ],
          "files": [
            "crates/pin-gitlab-ci/src/lib.rs",
            "crates/pin-gitlab-ci/tests/plugin.rs"
          ],
          "forbidden": [
            "changing snapshots",
            "README (M5b)"
          ],
          "goal": "RED: tests/plugin.rs `scan_selected_pins_component_default`: plan with `Selection { image_paths: [\"spec.inputs.image.default\"], .. }` against the fakes (start_fakes as in the existing tests); the edited text holds `default: alpine:3.20@sha256:<fake digest>`, and the job image is pinned as before. `image_paths_respect_kind_off`: with kind image off, no edit. `image_paths_keep_service_kind_off`: with `*.services.*` listed and kind service off, the service is not edited. `no_image_paths_no_new_targets`: an empty selection leaves the spec header untouched. GREEN: `GitlabCi::scan_selected` overrides the default: `discover_with(text, &sel.image_paths)` filtered by `sel.kinds`. Then run the gate.",
          "id": "M2.T4"
        }
      ]
    },
    {
      "acceptance": [
        "the registry client follows a redirect only within the origin (scheme, host, port) or cross-origin for 301–303, at most 10 hops, never https -> http",
        "the GitLab client follows same-origin redirects only",
        "an unfollowed redirect reaches the existing status handling (`token endpoint returned 307 Temporary Redirect at {realm}`, `gitlab api: 302 Found`)",
        "a cross-origin 307 from the token endpoint and a cross-origin GitLab 302 never reach the second server, so PRIVATE-TOKEN never arrives there",
        "list_tags fails with `{repo}: tag list next page is on another origin` instead of following",
        "an https registry whose challenge names an http realm fails with `{host}: token realm is not https`",
        "all existing tests pass unchanged",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [],
      "goal": "Credentials stay on their origin: one shared HTTP client builder with a redirect policy (registry and GitLab), tag-list paging on the base origin, no http token realm for an https registry (~330 lines, about half tests).",
      "id": "M3r",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib net:: && cargo clippy -p pin-core --no-default-features --all-targets -- -D warnings",
          "create": [
            "crates/pin-core/src/net.rs",
            "crates/pin-core/src/net/http.rs"
          ],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/net.rs",
            "crates/pin-core/src/net/http.rs",
            "crates/pin-core/src/lib.rs"
          ],
          "forbidden": [
            "new crates",
            "a method-dependent rule (the policy sees no method)"
          ],
          "goal": "API-shape RED: net/http.rs unit tests `same_origin_table` (scheme, host and port must all match; `https://h` = `https://h:443`; `http://h:5000` ≠ `https://h:5000`) and `redirect_decision_table` over `follow(kind, prev, next, status, hops)`: Registry same origin 307 -> follow; Registry cross-origin 301, 302 and 303 -> follow; Registry cross-origin 307 and 308 -> stop; Registry `https://h:5000` -> `http://h:5000` with 302 -> stop; SameOrigin same origin 302 -> follow; SameOrigin cross-origin 301 -> stop; either kind at 10 hops -> stop. GREEN: new net.rs that so far holds only `#[cfg(any(feature = \"oci\", feature = \"gitlab\"))] pub(crate) mod http;` (M3a-1 fills it) and `pub mod net;` in lib.rs; net/http.rs with `enum Redirects { Registry, SameOrigin }`, `same_origin(&reqwest::Url, &reqwest::Url)`, `follow(..) -> bool` and `client(Redirects) -> Result<reqwest::Client, String>` (30 s timeout, `redirect::Policy::custom` that decides with `follow` from `previous().last()` and `previous().len()`, error text `http client: {e}`), all per design §3a. Planted: drop the https -> http rule -> redirect_decision_table red.",
          "id": "M3r.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test redirects --test gitlab_client --test gitlab_hosts --test registry_hosts --test mock_registry",
          "create": [
            "crates/pin-core/tests/redirects.rs"
          ],
          "dependsOn": [
            "M3r.T1"
          ],
          "files": [
            "crates/pin-core/src/oci/registry.rs",
            "crates/pin-core/src/gitlab.rs",
            "crates/pin-core/tests/redirects.rs",
            "crates/pin-core/Cargo.toml"
          ],
          "forbidden": [
            "changing any error text",
            "changing existing tests"
          ],
          "goal": "RED: new tests/redirects.rs (a `[[test]]` with required-features [\"oci\", \"gitlab\", \"test-support\"] in pin-core/Cargo.toml). Each test has its own MockServers A and B, and B mounts a catch-all `.expect(0)` where it must stay untouched. `token_redirect_307_cross_origin_not_followed`: A challenges with `Bearer realm=\"{A}/token\",…`; `GET /token` answers 307 `Location: {B}/token`; err.to_string() == format!(\"unresolved: token endpoint returned 307 Temporary Redirect at {A}/token\"). `gitlab_redirect_cross_origin_not_followed`: `GitLabClient::new(A, Some(\"glpat-SECRET-VALUE-R\"), false)`; the tag endpoint answers 302 `Location: {B}{same path}`; the error contains `gitlab api: 302 Found`. `manifest_redirect_cross_origin_302_followed` (guard (green at RED)): A's manifest HEAD answers 302 to B, B answers 200 with a docker-content-digest header, and the digest resolves. `gitlab_redirect_same_origin_followed` (guard (green at RED)): 301 to another path on A, then 200, and the ref resolves. GREEN: `RegistryClient::try_new` builds its client with `net::http::client(Redirects::Registry)`, `GitLabClient::try_new` with `client(Redirects::SameOrigin)`. Planted: (a) `follow` also allows cross-origin 307/308 -> token_redirect_307_cross_origin_not_followed red; (b) GitLab built with `Redirects::Registry` -> gitlab_redirect_cross_origin_not_followed red; (c) the registry built with `Redirects::SameOrigin` -> manifest_redirect_cross_origin_302_followed red; (d) the GitLab policy refuses every redirect -> gitlab_redirect_same_origin_followed red.",
          "id": "M3r.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test redirects --test registry_hosts --lib net:: && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M3r.T2"
          ],
          "files": [
            "crates/pin-core/src/net/http.rs",
            "crates/pin-core/src/oci/registry.rs",
            "crates/pin-core/tests/redirects.rs"
          ],
          "forbidden": [
            "echoing the Link URL or the realm in an error",
            "changing existing tests"
          ],
          "goal": "RED: tests/redirects.rs `list_tags_cross_origin_link_not_followed` (A's tags/list answers 200 `{\"tags\":[\"1\"]}` with `Link: <{B}/v2/r/tags/list?last=1>; rel=\"next\"`; B `.expect(0)`; err.to_string() == \"unresolved: r: tag list next page is on another origin\") and `list_tags_relative_link_followed` (guard (green at RED): a Hub-style `/v2/r/tags/list?last=1` link is still followed). net/http.rs unit `realm_allowed_table` (https request + https realm -> true; https request + http realm -> false; http request + http realm -> true; http request + https realm -> true; an unparseable realm -> true, so today's builder error stays). GREEN: list_tags parses base and next as `reqwest::Url` and returns `RegError::Unresolved(\"{repo}: tag list next page is on another origin\")` unless `same_origin`; challenge_retry checks `realm_allowed(url, realm)` before cached_token and otherwise returns `RegError::Unresolved(\"{host}: token realm is not https\")`. Planted: (a) drop the origin check -> list_tags_cross_origin_link_not_followed red; (b) `realm_allowed` always true -> realm_allowed_table red; (c) refuse relative links too -> list_tags_relative_link_followed red. Then run the gate.",
          "id": "M3r.T3"
        }
      ]
    },
    {
      "acceptance": [
        "retry_after passes its table (delta-seconds, IMF-fixdate, a past date = 0, garbage = None, a delta-seconds overflow = Duration::MAX, which is over any cap)",
        "backoff stays within [b/2, b) per retry and caps at 8 s",
        "SystemClock jitter is in [0, 1)",
        "FakeClock records sleeps, advances now, and `set_now` sets it",
        "Trace is off by default and never evaluates a line when off",
        "NetConfig's Default and Debug are written by hand (Debug shows `Trace(on)` or `Trace(off)`)",
        "Cooldown keeps the later not_before per `host:port`, and a cooldown wait never exceeds the remaining budget",
        "no Cargo.lock change",
        "clippy feature matrix green",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M3r"
      ],
      "goal": "pin-core net core, pure part: RetryPolicy, retry_after, backoff, Clock/SystemClock/FakeClock, Trace, NetConfig, Cooldown (~300 lines, about half tests).",
      "id": "M3a-1",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib net::",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/net.rs"
          ],
          "forbidden": [
            "new crates (httpdate as a direct dep)",
            "reading the process env"
          ],
          "goal": "API-shape RED: net.rs unit tests `retry_after_parses` (delta-seconds \"2\" -> 2 s; IMF-fixdate T+3 s against now = T -> 3 s; a past date -> 0; \"soon\", \"-1\" and \"\" -> None; \"99999999999999999999\" (overflows u64) -> Some(Duration::MAX)) and `backoff_is_bounded` (j = 0 -> 0.5, 1, 2 s; j -> 1 -> < 1, 2, 4 s; the 8 s cap at retry 5). GREEN: `RetryPolicy` with Default (4, 30 s, 60 s, 1 s, 8 s), `retry_after(value, now)` and `backoff(policy, retry_no, jitter)` per design §3, always compiled. Planted: overflow -> None -> retry_after_parses red.",
          "id": "M3a-1.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib net:: && git diff --quiet HEAD -- Cargo.lock",
          "create": [],
          "dependsOn": [
            "M3a-1.T1"
          ],
          "files": [
            "crates/pin-core/src/net.rs",
            "crates/pin-core/Cargo.toml"
          ],
          "forbidden": [
            "tokio \"process\"",
            "fastrand or any new crate"
          ],
          "goal": "API-shape RED: net.rs unit tests `fake_clock_records_and_advances` (sleep 2 s -> slept == [2 s] and now == T+2 s; `set_now(T)` -> now == T; jitter() == 0.0), `system_jitter_in_unit_interval` (10 000 draws, each in [0, 1)), `trace_collects_in_order` (a collecting Trace keeps emission order; `Trace::default()` is off and its `emit` never calls the closure, so a counter stays 0), `net_config_default_and_debug` (Default: trace off and RetryPolicy::default(); the Debug text contains `Trace(off)`). GREEN: `Clock`, `SystemClock` (tokio::time::sleep; jitter = `(h >> 11) as f64 / (1u64 << 53) as f64`, h from a RandomState-hashed counter), `FakeClock` (`#[cfg(any(test, feature = \"test-support\"))]`: new, set_now, slept), `Trace` (to, is_on, emit), `NetConfig { trace, retry, clock }` with Default and Debug written by hand (a derive does not compile for `Arc<dyn Clock>`); tokio features [\"sync\", \"time\"] in pin-core/Cargo.toml. Planted: `Trace::emit` evaluates the closure when off -> trace_collects_in_order red.",
          "id": "M3a-1.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib net:: && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M3a-1.T2"
          ],
          "files": [
            "crates/pin-core/src/net/http.rs"
          ],
          "forbidden": [
            "reqwest types in net.rs"
          ],
          "goal": "RED: net/http.rs unit tests `cooldown_keeps_max_and_counts_down` (note(\"h:443\", T+5 s), then note(\"h:443\", T+3 s): remaining at T == 5 s, at T+5 s == 0, and \"other:443\" at T == 0) and `cooldown_wait_capped_by_budget` (`cooldown_wait(5 s, waited 58 s, budget 60 s) == 2 s`; waited ≥ budget -> 0). GREEN: `pub(crate) struct Cooldown(HashMap<String, SystemTime>)` with `note` (keeps the max) and `remaining`, plus `cooldown_wait`, marked `// used from M3a-2`. Planted: `note` overwrites -> cooldown_keeps_max_and_counts_down red. Then run the gate.",
          "id": "M3a-1.T3"
        }
      ]
    },
    {
      "acceptance": [
        "digest, token, Basic, tag-list and Hub requests retry 429/503 per D64 (4 attempts, Retry-After ≤ 30 s honoured, longer gives up at once, backoff 0.5/1/2 s with jitter 0, 60 s budget) with FakeClock-recorded waits and no real sleep",
        "after a 429 with Retry-After 5 on one host the next request to that `host:port` waits 5 s first, and other hosts do not wait",
        "the final error texts are byte-identical to today",
        "hub_api.rs::hub_429_error passes unchanged",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M3a-1"
      ],
      "goal": "Net::send: 429/503 retry and the per-host cooldown on every registry, token and Hub request (~380 lines, about half tests).",
      "id": "M3a-2",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test retry --test mock_registry --test registry_hosts --test redirects",
          "create": [
            "crates/pin-core/tests/retry.rs"
          ],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/net/http.rs",
            "crates/pin-core/src/oci/registry.rs",
            "crates/pin-core/tests/retry.rs",
            "crates/pin-core/Cargo.toml"
          ],
          "forbidden": [
            "changing any error text",
            "retrying statuses other than 429/503 or transport errors"
          ],
          "goal": "RED: new tests/retry.rs (a `[[test]]` with required-features [\"oci\", \"test-support\"] in pin-core/Cargo.toml), wiremock + FakeClock + an `Instant` guard (< 1 s) in each test, all against `RegistryClient::new(..).with_net(cfg)`: `retry_429_then_200_registry` (slept == [500ms]), `retry_after_seconds_honoured` ([2s]), `retry_after_http_date_honoured` ([3s]), `retry_503_then_200`, `gives_up_after_4_attempts_with_existing_text` (`.expect(4)`, slept == [0.5, 1, 2] s, err.to_string() == the pre-change text `network error: 429 Too Many Requests at /v2/library/alpine/manifests/3.20`), `retry_after_over_cap_gives_up_at_once` (`.expect(1)`, slept empty), `budget_caps_total_wait` (budget 2 s -> 3 requests, [0.5, 1] s). Stubs first: `with_net` drops the config. GREEN: `Net { cfg, cooldown }` in net/http.rs with `new`, `trace` and `send` per design §3 steps 1 and 3–8 (step 2, the cooldown, follows in T3); `RegistryClient.net` plus `pub fn with_net(self, NetConfig) -> Self`; the digest HEAD, get_authed and retry_request send through `self.net.send(req)`. Planted: (a) ignore max_attempts (loop until the budget) -> gives_up_after_4_attempts_with_existing_text red; (b) SystemClock instead of the injected clock -> gives_up_after_4_attempts_with_existing_text red (slept empty, and the < 1 s guard fails after ≥ 3.5 s of real sleep).",
          "id": "M3a-2.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test retry --test hub_api --test registry_hosts",
          "create": [],
          "dependsOn": [
            "M3a-2.T1"
          ],
          "files": [
            "crates/pin-core/src/oci/registry.rs",
            "crates/pin-core/tests/retry.rs"
          ],
          "forbidden": [
            "changing hub_api.rs",
            "changing any error text"
          ],
          "goal": "RED: tests/retry.rs `token_endpoint_retry_429`, `hub_api_retry_429_then_200`, `basic_challenge_retry_429` (JFrog-style Basic challenge: the credentialed retry gets 429, then 200) and `list_tags_retry_429` (guard (green at RED): list_tags already sends through get_authed). GREEN: challenge_retry's Basic branch, tag_timestamps and fetch_token send through `self.net.send`; replace the \"No retry on 429\" sentence in the tag_timestamps doc. Planted: (a) leave fetch_token on `self.http` -> token_endpoint_retry_429 red; (b) put get_authed back on `self.http` -> list_tags_retry_429 red.",
          "id": "M3a-2.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test retry --test hub_api --test mock_registry --test registry_hosts --test redirects && ! grep -rn 'used from M3a-2' crates/pin-core/src && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M3a-2.T2"
          ],
          "files": [
            "crates/pin-core/src/net/http.rs",
            "crates/pin-core/tests/retry.rs"
          ],
          "forbidden": [
            "holding the cooldown guard across `.await`",
            "setting a cooldown on a give-up"
          ],
          "goal": "RED: tests/retry.rs `cooldown_shared_per_host`, run sequentially (design §3): FakeClock at T; request A to host H answers 429 + `Retry-After: 5` once, then 200 -> slept == [5s]; `clock.set_now(T)`; request B to H -> slept == [5s, 5s]; request C to a second MockServer (another port) -> slept stays [5s, 5s]. GREEN: `Net.cooldown: Arc<std::sync::Mutex<Cooldown>>` keyed `host:port` (`port_or_known_default`); step 2 sleeps `cooldown_wait(remaining, waited, budget)` and adds it to `waited`; step 8 notes `now + w`; the guard is dropped before every `.await`; remove the `used from M3a-2` marks. Planted: skip the cooldown check -> cooldown_shared_per_host red (slept == [5s]). Then run the gate.",
          "id": "M3a-2.T3"
        }
      ]
    },
    {
      "acceptance": [
        "GitLab API 429/503 retry like the registry, and the final `gitlab api: rate limited (429), retry later` is unchanged",
        "with a Trace on, each request emits `http {METHOD} {url} -> {code}` (with ` www-authenticate: …` on challenges) for the request URL before redirects, each retry `retry {host}: {code}, attempt n/4 in Xs (retry-after|backoff)`, each give-up `retry {host}: {code}, giving up (…)`, each cooldown wait `cooldown {host}: waiting Xs`, and each GitLab client build `creds gitlab {host}: …`",
        "`{url}` drops userinfo and fragment and prints query values outside the allow-list as `REDACTED`",
        "`{www}` maps control characters to `?` and is cut to at most 512 bytes on a char boundary",
        "no Authorization, PRIVATE-TOKEN, JOB-TOKEN, credential or token-body value ever appears in a line",
        "Ctx::oci() and Ctx::gitlab() use ResolverEnv.net",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M3a-2"
      ],
      "goal": "GitLab retry, HTTP/retry/cooldown debug lines, redact_url over reqwest::Url, ResolverEnv.net wiring, GitLab credential-source line (~320 lines).",
      "id": "M3b",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test gitlab_client --test redirects",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/gitlab.rs",
            "crates/pin-core/tests/gitlab_client.rs"
          ],
          "forbidden": [
            "changing gitlab error texts"
          ],
          "goal": "RED: gitlab_client.rs `gitlab_retry_429_then_200` (FakeClock; `.expect(2)`; resolves). The existing `http_429_unresolved` gets `.with_net(NetConfig { clock: FakeClock::new(UNIX_EPOCH), ..Default::default() })` with its assertion unchanged. Reason: under the default policy it would sleep 3.5 s for real. Stubs first: `GitLabClient::with_net` drops the config. GREEN: `GitLabClient.net` plus `with_net`; get_text sends through `self.net.send(req)`.",
          "id": "M3b.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test retry --lib net::",
          "create": [],
          "dependsOn": [
            "M3b.T1"
          ],
          "files": [
            "crates/pin-core/src/net/http.rs",
            "crates/pin-core/tests/retry.rs"
          ],
          "forbidden": [
            "a hand-written URL parser",
            "logging request headers or bodies",
            "logging in any place other than Net::send and the creds sites"
          ],
          "goal": "RED: tests/retry.rs `debug_lines_http_and_retry` with a collecting Trace; the lines are exactly the design §5 formats for a 401 -> token -> 429 -> 200 flow (http HEAD … -> 401 www-authenticate: Bearer realm=\"…\"…, http GET {realm}?service=…&scope=… -> 200 with the scope form-urlencoded as reqwest sends it, `scope=repository%3Alibrary%2Falpine%3Apull`, retry 127.0.0.1:{port}: 429, attempt 2/4 in 0.5s (backoff), http HEAD … -> 200). `debug_cooldown_line`: the M3a-2.T3 flow with a collecting Trace emits `cooldown 127.0.0.1:{port}: waiting 5.0s` before request B. `debug_never_prints_credentials`: Basic creds `u` / `pw-SECRET-VALUE-1`, a token body `{\"token\":\"tok-SECRET-VALUE-2\"}`, a GitLab PRIVATE-TOKEN `glpat-SECRET-VALUE-3`; no line contains `SECRET-VALUE` or the base64 of `u:pw-SECRET-VALUE-1`. `transport_error_line_has_no_url_query`. net/http.rs units `redact_url_table` (over `reqwest::Url`: `https://u:p@h/x` -> `https://h/x`; `?service=a&scope=b` kept; `?token=x&page=2` -> `?token=REDACTED&page=2`; `#frag` dropped; `http://[::1]:5000/v2/` unchanged; the percent-encoded name `to%6Ben=x` -> `token=REDACTED`) and `www_sanitised` (`\\r\\n` -> `??`; 600 × `é` -> at most 512 bytes and still valid UTF-8). Stubs first: `redact_url` returns `url.to_string()`. GREEN: `redact_url(&reqwest::Url) -> String` and `sanitise_www` in net/http.rs per design §5 (`set_username(\"\")`, `set_password(None)`, `set_fragment(None)`, the query rebuilt from `query_pairs()` against the allow-list); emit the lines in Net::send (`e.without_url()` for transport errors). Planted: (a) add the Authorization header value to the http line -> debug_never_prints_credentials red; (b) keep every query value -> redact_url_table red; (c) cut `{www}` at byte 512 without the boundary check -> www_sanitised red.",
          "id": "M3b.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib run:: && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M3b.T2"
          ],
          "files": [
            "crates/pin-core/src/run.rs"
          ],
          "forbidden": [
            "reading the process env",
            "changing GitlabEnv::auth_for semantics"
          ],
          "goal": "RED: run.rs unit tests: `resolver_env_net_default_is_off` (Trace off, RetryPolicy::default()); `ctx_clients_use_env_net` (a ResolverEnv with FakeClock and a collecting Trace; a GitLab 429 then 200 through Ctx::gitlab_resolve records a retry line; an OCI 429 through Ctx::oci_digest likewise); `gitlab_creds_line_per_auth` (4 cases: `creds gitlab {host}: GITLAB_TOKEN (PRIVATE-TOKEN)`, `CI_JOB_TOKEN (JOB-TOKEN)`, `[hosts] token-env binding (PRIVATE-TOKEN)`, `anonymous`). Stubs first: the field exists unwired. GREEN: `ResolverEnv.net: NetConfig` (Default; the `..Default::default()` literals still compile); `Ctx::oci()` and `Ctx::gitlab()` call `.with_net(self.env.net.clone())`; Ctx::gitlab emits the creds line once per host. Then run the gate.",
          "id": "M3b.T3"
        }
      ]
    },
    {
      "acceptance": [
        "normalise_key passes its table (keys with a scheme and `<docker alias>/v1/` with or without a scheme are host keys, other keys with `/` are repo-path keys, docker.io aliases fold to docker.io)",
        "the lookup host folds through the same alias function",
        "the candidate files follow the tier order (T2 `$REGISTRY_AUTH_FILE`, then `$DOCKER_CONFIG/config.json`, and T3 `$XDG_RUNTIME_DIR/containers/auth.json`, then `$XDG_CONFIG_HOME/containers/auth.json` or else `~/.config/containers/auth.json`, then `~/.docker/config.json` only while DOCKER_CONFIG is unset)",
        "relative or empty location values are never candidates, and a relative DOCKER_CONFIG still hides `~/.docker`",
        "the host step tries today's exact spellings in order, then other host keys sorted by raw key, and the first present entry decides",
        "the repo-path step tries the longest path-segment prefix first and skips unusable entries",
        "credHelpers keeps host keys only",
        "a file that does not parse gives the fixed reason `invalid JSON`",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M3b"
      ],
      "goal": "Credential sources, pure part: key normalisation, docker.io aliases, repository candidates, candidate files per tier, AuthFile parsing with the within-file host and repo-path steps (~340 lines, about half tests).",
      "id": "M4a-1",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --features oci --lib oci::creds::",
          "create": [
            "crates/pin-core/src/oci/creds.rs"
          ],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/src/oci/mod.rs"
          ],
          "forbidden": [
            "moving Creds, HostCreds or entry_to_creds out of registry.rs (keep the diff small)"
          ],
          "goal": "API-shape RED: new oci/creds.rs unit tests `normalise_key_table` (`https://index.docker.io/v1/` -> Host docker.io; `index.docker.io/v1/` -> Host docker.io; `docker.io/v1` -> Host docker.io; `registry-1.docker.io` -> Host docker.io; `https://h/some/path` -> Host h; `http://h` -> Host h; `h` -> Host h; `h:5000` -> Host h:5000; `h/ns/repo/` -> Repo h/ns/repo; `index.docker.io/library/x` -> Repo docker.io/library/x; `localhost:5000/ns` -> Repo localhost:5000/ns), `canonical_host_table` (`index.docker.io`, `registry-1.docker.io` and `docker.io` -> `docker.io`; `ghcr.io` and `h:5000` unchanged) and `repo_candidates_longest_first` (h, a/b/c -> [h/a/b/c, h/a/b, h/a]; segment boundary: h/team is not a prefix of h/teamx/app). GREEN: `enum Key { Host(String), Repo(String) }`, `normalise_key(&str) -> Key`, `canonical_host(&str) -> &str` and `repo_candidates(host, repo) -> Vec<String>` per design §6.1, marked `// used from M4a-2`.",
          "id": "M4a-1.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --features oci --lib oci::creds::",
          "create": [],
          "dependsOn": [
            "M4a-1.T1"
          ],
          "files": [
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/src/run.rs"
          ],
          "forbidden": [
            "reading files in this task",
            "std::env reads"
          ],
          "goal": "RED: creds.rs `auth_file_candidates` tests over `CredLocations` literals (pure, no IO), each asserting the exact `(tier, label, path)` list: `t2_order_registry_auth_file_then_docker_config`, `t3_order_xdg_runtime_then_config_then_docker`, `xdg_config_home_replaces_dot_config`, `docker_config_hides_home_docker` (also when DOCKER_CONFIG is relative), `relative_locations_ignored` (relative REGISTRY_AUTH_FILE, DOCKER_CONFIG, XDG_RUNTIME_DIR and XDG_CONFIG_HOME are never candidates; a relative XDG_CONFIG_HOME falls back to `~/.config`, as the XDG spec says; without HOME there are no `~` files). Stubs first: an empty list. GREEN: in run.rs (always compiled, next to RegistryEnv) `pub struct CredLocations { registry_auth_file, docker_config, xdg_runtime_dir, xdg_config_home: Option<PathBuf>, path: Vec<PathBuf> }` with Default and no home field (ResolverEnv.home stays the one source); in creds.rs `auth_file_candidates(home: Option<&Path>, loc: &CredLocations) -> Vec<(Tier, String, PathBuf)>` per design §6.1. Planted: put `~/.docker` before the containers files -> t3_order_xdg_runtime_then_config_then_docker red.",
          "id": "M4a-1.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib oci:: && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M4a-1.T2"
          ],
          "files": [
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/src/oci/registry.rs"
          ],
          "forbidden": [
            "changing entry_to_creds semantics (M4b)",
            "changing existing registry.rs unit tests"
          ],
          "goal": "RED: creds.rs AuthFile tests over JSON text (no files): `host_spelling_order_kept` (docker.io: key `docker.io` with user \"last\" and `https://index.docker.io/v1/` with user \"first\" -> first; host h with only `http://h` and `https://h/some/path` -> the `http://h` entry, the lower raw key), `host_step_first_present_decides` (an unusable exact spelling yields None, no fall-through: today's rule), `explicit_index_docker_io_uses_docker_io_entry` (lookup host `index.docker.io` finds `https://index.docker.io/v1/`), `repo_path_longest_prefix_wins` (H/a/b beats H/a beats H), `repo_path_segment_boundary`, `unusable_repo_entry_falls_through` (H/a/b unusable -> H/a, and H/a/b is reported for the debug line), `cred_helpers_host_keys_only` (`{\"credHelpers\":{\"h\":\"x\",\"h/ns\":\"y\"}}` keeps h only), `invalid_json_reason_is_fixed` (`{not json SECRET-VALUE` -> Err(\"invalid JSON\")). Stubs first. GREEN: `AuthFile { tier, label, entries: Vec<AuthEntry { raw, key, creds: Option<HostCreds> }>, cred_helpers: BTreeMap<String, String>, creds_store: Option<String> }` (entries in serde_json map order, which is sorted by raw key) with `parse(tier, label, text)`, `host_step(host)` and `repo_step(host, repo, &mut skipped)` per design §6.3; entry_to_creds stays in registry.rs as `pub(crate)`, unchanged. Planted: host step in raw-key order without the exact spellings first -> host_spelling_order_kept red. Then run the gate.",
          "id": "M4a-1.T3"
        }
      ]
    },
    {
      "acceptance": [
        "T1 env beats every file and applies to the docker.io aliases",
        "the first yielding file wins (no merge)",
        "lookup is memoised per (host, repo) and emits exactly one `creds {host}/{repo}: …` line",
        "missing, unreadable and invalid files are named in the none line with the fixed words `missing`, `unreadable` and `invalid JSON`",
        "`Creds::load_from` (process env + `~/.docker`, test-support), `load_from_env` and `for_host` keep their meaning, so the existing registry.rs unit tests pass unchanged",
        "ResolverEnv::from_vars fills cred_locations from DOCKER_CONFIG, REGISTRY_AUTH_FILE, XDG_RUNTIME_DIR, XDG_CONFIG_HOME and PATH (absolute entries only) without touching REGISTRY_VARS",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M4a-1"
      ],
      "goal": "Creds::load over all tiers, the memoised (host, repository) lookup with its creds and none debug lines, ResolverEnv.cred_locations (~300 lines, about half tests).",
      "id": "M4a-2",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib oci::",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/src/oci/registry.rs"
          ],
          "forbidden": [
            "running helpers (M4c-1, M4c-2)",
            "changing existing registry.rs unit tests",
            "holding the memo guard across `.await`"
          ],
          "goal": "RED: creds.rs tests over a fresh home (the existing fresh_home helper; design §6.6), each asserting `Found.source`: `t1_env_beats_files`, `t1_env_applies_to_docker_aliases` (DOCKERHUB_* for an `index.docker.io/...` lookup), `registry_auth_file_beats_docker_config`, `first_file_wins_no_merge`, `missing_and_invalid_files_listed_in_none` (the exact none line `creds h/r: none (searched: T1 env; T2 $REGISTRY_AUTH_FILE {p} (missing); T3 {q} (invalid JSON))`), `lookup_memoised_line_once` (4 sequential lookups of one (host, repo) -> 1 line). Stubs first: `lookup` returns None. GREEN: `Creds` gains `files: Arc<Vec<AuthFile>>`, `searched: Arc<Vec<String>>` and `memo: Arc<std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<Found>>>>>>`; `Creds::load(home, &CredLocations, env)`; `pub(crate) async fn lookup(&self, host, repo, &Trace) -> Option<Found>` (the cell is taken under the std Mutex, the guard dropped, then `get_or_init`; the line is emitted inside the init), marked `// used from M4a-3`; `Found { creds, source, id }`; `impl PartialEq for Creds` by hand (compares the T1 map and the files, ignores searched and memo, and a parsed file without auths, credHelpers or credsStore counts as absent), so `creds_none_is_default` and `creds_missing_home_malformed` stay unchanged; `load_from` keeps its process-env read (driver.rs relies on it). Planted: drop the memo -> lookup_memoised_line_once red.",
          "id": "M4a-2.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib run:: && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M4a-2.T1"
          ],
          "files": [
            "crates/pin-core/src/run.rs"
          ],
          "forbidden": [
            "adding location vars to REGISTRY_VARS",
            "std::env reads"
          ],
          "goal": "RED: run.rs unit test `from_vars_builds_cred_locations`: DOCKER_CONFIG, REGISTRY_AUTH_FILE, XDG_RUNTIME_DIR and XDG_CONFIG_HOME go into `ResolverEnv.cred_locations` (empty values dropped, relative ones kept for auth_file_candidates to judge); PATH keeps only its absolute entries; REGISTRY_VARS is unchanged; RegistryEnv Debug prints no value. The existing tests at run.rs:1031-1048 stay unchanged. Stubs first: `from_vars` leaves cred_locations default. GREEN: `CredLocations::from_vars(vars)`; `ResolverEnv.cred_locations`; `creds()` = `Creds::load(self.home.as_deref(), &self.cred_locations, |v| self.registry.get(v))`. Planted: keep relative PATH entries -> from_vars_builds_cred_locations red. Then run the gate.",
          "id": "M4a-2.T2"
        }
      ]
    },
    {
      "acceptance": [
        "the registry client looks credentials up by (host, repository) for Bearer and Basic challenges",
        "per-repo credentials never share a Bearer token (TokenKey carries cred_id)",
        "a repo-path entry is never used for a sibling repository",
        "users with only `~/.docker/config.json` see no change",
        "README Per-host logins has the tier table",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M4a-2"
      ],
      "goal": "(host, repository) lookups in the registry client, TokenKey with the credential identity, README tier table (~260 lines).",
      "id": "M4a-3",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test registry_hosts --test mock_registry --test redirects && ! grep -rn 'used from M4a-3' crates/pin-core/src",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/oci/registry.rs",
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/tests/registry_hosts.rs"
          ],
          "forbidden": [
            "replaying a token to another host",
            "changing existing registry_hosts tests"
          ],
          "goal": "RED: registry_hosts.rs `per_repo_creds_never_share_a_token` (design §6.2: the same `scope=\"aws\"` for both repos, the token mock keyed on the Basic header, `.expect(2)`), `basic_challenge_uses_repo_path_entry` (JFrog-style Basic challenge; the `H/docker-local` entry is sent for `H/docker-local/app`), `repo_path_entry_not_used_for_sibling_repo` (`H/other/app` gets the host entry, or none). GREEN: thread `repo` through challenge_retry, cached_token and fetch_token; use `self.creds.lookup(host, repo, self.net.trace())`; `TokenKey = [String; 5]` with cred_id (\"anonymous\" without credentials); remove the `used from M4a-3` marks. Planted: drop cred_id from TokenKey -> per_repo_creds_never_share_a_token red (\"authentication failed\").",
          "id": "M4a-3.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && bash scripts/check-readme-anchors.sh && grep -q 'REGISTRY_AUTH_FILE' README.md && grep -q 'XDG_RUNTIME_DIR' README.md && grep -q 'XDG_CONFIG_HOME' README.md && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M4a-3.T1"
          ],
          "files": [
            "README.md"
          ],
          "forbidden": [
            "renaming the Per-host logins heading",
            "spec edits"
          ],
          "goal": "README `### Per-host logins`: the tier table (design §6.1, with `$XDG_CONFIG_HOME`, and \"a set DOCKER_CONFIG hides `~/.docker`, even a relative one\"); the final within-file order (credHelpers[host] > repo-path auths > credsStore > host auths), with helper details deferred to M4c-2's paragraph; \"first file wins, no cross-file merge\"; `$REGISTRY_AUTH_FILE` does not hide the other files (a deviation from containers); the podman-before-docker note; \"run with --debug\". Then run the gate.",
          "id": "M4a-3.T2"
        }
      ]
    },
    {
      "acceptance": [
        "a non-empty config `identitytoken` yields `HostCreds::Refresh` (Debug redacted), also when the entry has `auth` or username+password as well (the `az acr login` entry)",
        "a Bearer challenge with Refresh credentials POSTs the form `grant_type=refresh_token&service=…&scope=…&client_id=pin-toolkit&refresh_token=…` to the realm and never GETs",
        "the refresh token never reaches another host through a redirect",
        "401/403 give the existing `{host}: token denied — docker login {host}`",
        "a Basic challenge with Refresh credentials gives the existing basic-login error",
        "README GCP/ACR rows corrected",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M4a-3"
      ],
      "goal": "identitytoken as an OAuth2 refresh token that takes precedence over auth (POST grant_type=refresh_token) (~200 lines).",
      "id": "M4b",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib oci::",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/oci/registry.rs"
          ],
          "forbidden": [
            "changing other existing tests"
          ],
          "goal": "RED: registry.rs unit tests `acr_style_entry_uses_identitytoken` (the exact `az acr login` entry `{\"auth\":\"MDAwMDAwMDAtMDAwMC0wMDAwLTAwMDAtMDAwMDAwMDAwMDAwOg==\",\"identitytoken\":\"SECRET-VALUE-ACR\"}`, i.e. user 00000000-0000-0000-0000-000000000000 with an empty password -> `Refresh { token: \"SECRET-VALUE-ACR\" }`) and `empty_identitytoken_ignored` (`auth` = base64 of `u:p` plus `\"identitytoken\": \"\"` -> Basic u/p). `creds_config_identitytoken` now expects Refresh (reason: it asserted the wrong semantics, D70). `creds_env_beats_config` stays unchanged (the env wins over its identitytoken). Stubs first: the variant `HostCreds::Refresh { token }` with redacting Debug, handled like Bearer at the existing match sites. GREEN: entry_to_creds checks a non-empty identitytoken first, then username+password, then auth. Planted: identitytoken checked after auth -> acr_style_entry_uses_identitytoken red.",
          "id": "M4b.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test registry_hosts --test redirects && cargo test -p pin-core --all-features --lib oci::",
          "create": [],
          "dependsOn": [
            "M4b.T1"
          ],
          "files": [
            "crates/pin-core/src/oci/registry.rs",
            "crates/pin-core/tests/registry_hosts.rs",
            "crates/pin-core/tests/redirects.rs"
          ],
          "forbidden": [
            "a GET fallback",
            "logging the form body"
          ],
          "goal": "RED: registry_hosts.rs: `gcp_identitytoken_flow` is rewritten as `identitytoken_refresh_flow` (reason: it asserted the wrong semantics, D70) with the az acr login entry: a POST matcher with `body_string_contains(\"grant_type=refresh_token\")` and `body_string_contains(\"refresh_token=SECRET-VALUE-ACR\")`, the GET token mock `.expect(0)`, and the digest resolves. New: `refresh_token_denied_text` (POST 401 -> the exact existing denied text) and `refresh_creds_on_basic_challenge`. tests/redirects.rs `refresh_token_not_sent_across_redirect` (guard (green at RED) through M3r's policy): a realm answering 307 to B leaves B untouched (`.expect(0)`), and a realm answering 302 to B never delivers a request whose body or query contains `refresh_token` to B (a custom matcher with `.expect(0)`, then a catch-all 404). GREEN: fetch_token POSTs `.form(&[...])` for Refresh; challenge_retry's Basic branch treats Refresh like Bearer (the existing error). Planted: (a) send Refresh as a GET Bearer -> identitytoken_refresh_flow red; (b) `Redirects::Token` allows cross-origin 307 (or fetch_token uses the `Redirects::Registry` client) -> refresh_token_not_sent_across_redirect red.",
          "id": "M4b.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && ! grep -n 'identitytoken.*sent as.*Bearer' README.md && bash scripts/check-readme-anchors.sh && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M4b.T2"
          ],
          "files": [
            "README.md"
          ],
          "forbidden": [
            "spec edits"
          ],
          "goal": "README Per-host logins: fix the GCP row (gcloud configures credHelpers -> docker-credential-gcloud, Basic `oauth2accesstoken`) and add an ACR row (`az acr login` writes identitytoken, used as an OAuth2 refresh token, and it beats the placeholder `auth` in the same entry). Then run the gate.",
          "id": "M4b.T3"
        }
      ]
    },
    {
      "acceptance": [
        "names outside `[A-Za-z0-9_.-]+` are rejected",
        "the program lookup probes only absolute PATH dirs (never a relative or empty entry) and wants a regular file with an exec bit, checked with fs::metadata (symlinks followed)",
        "the child gets `get` as its only argument, the server on stdin, `env_clear()` plus the HelperEnv allow-list (PATH = the absolute dirs only, pin-toolkit's own credential variables never pass), current_dir = HOME when absolute or else `/`, and stderr = /dev/null",
        "stdout is read on a thread, capped at 64 KiB, and never logged or echoed",
        "the run ends at the timeout even while a grandchild holds stdout (recv_timeout, kill and wait the child, reader detached, grandchildren not killed: D72)",
        "every failure reason is one of the fixed texts of design §5",
        "`<token>` maps to Refresh",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M4b"
      ],
      "goal": "Credential-helper runner: name check, absolute-PATH program lookup, allow-listed environment, safe cwd, bounded run (~400 lines, about half tests).",
      "id": "M4c-1",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib oci::creds:: && cargo test -p pin-core --all-features --lib run::",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/src/run.rs"
          ],
          "forbidden": [
            "Command with a shell",
            "PATH lookup by the OS (always spawn by absolute path)",
            "symlink_metadata for the probe"
          ],
          "goal": "API-shape RED: creds.rs unit tests `helper_name_valid` (ok: `desktop`, `ecr-login`, `a_b.c`; rejected: \"\", `../x`, `a/b`, `a b`, `$(x)`), `helper_program_probes_absolute_dirs_only` (dirs [\"\", \"rel\", \"/abs/empty\", \"/abs/has\"]; the `exists` closure records every probed path and answers true for \"rel/docker-credential-x\" and \"/abs/has/docker-credential-x\" -> \"/abs/has/docker-credential-x\", and every recorded probe is absolute), `server_for_host` (docker.io and its aliases -> `https://index.docker.io/v1/`; `h:5000` -> `h:5000`); run.rs unit tests `helper_env_allow_list` (from a vars map: keeps HOME, LANG, LC_ALL, XDG_RUNTIME_DIR, DBUS_SESSION_BUS_ADDRESS, GNUPGHOME, PASSWORD_STORE_DIR, AWS_PROFILE, CLOUDSDK_CONFIG, AZURE_CONFIG_DIR, https_proxy and SSL_CERT_FILE; drops GITLAB_TOKEN, CI_JOB_TOKEN, DOCKERHUB_USER, DOCKERHUB_TOKEN, GITHUB_TOKEN and FOO; PATH \":rel:/a:/b\" -> \"/a:/b\"; Debug prints names only) and `helper_cwd_choice` (absolute HOME -> HOME; relative or no HOME -> \"/\"). GREEN: `valid_helper_name`, `helper_program(name, dirs, exists: impl Fn(&Path) -> bool) -> Option<PathBuf>` plus the production probe `is_exec_file` (fs::metadata), `server_for_host`; in run.rs `HelperEnv` (names and prefixes per design §6.5, Debug names only), `CredLocations.helper_env` filled by `CredLocations::from_vars`, and `helper_cwd(home)`; all marked `// used from M4c-2`.",
          "id": "M4c-1.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib oci::creds::",
          "create": [],
          "dependsOn": [
            "M4c-1.T1"
          ],
          "files": [
            "crates/pin-core/src/oci/creds.rs"
          ],
          "forbidden": [
            "tokio::process",
            "reading or logging helper stderr",
            "returning stdout text in errors"
          ],
          "goal": "RED: `#[cfg(unix)]` creds.rs tests with `#!/bin/sh` helper scripts in a fresh dir under target/; the child's PATH is built from the test process's absolute PATH entries, so `cat`, `sleep` and `readlink` resolve in the Nix sandbox too. `run_helper_basic`, `run_helper_token_username_is_refresh`, `helper_env_is_allow_listed` (the vars hold AWS_PROFILE=p, FOO=bar and GITLAB_TOKEN=SECRET-VALUE-G; the script answers Username=`${AWS_PROFILE-unset}|${FOO-unset}|${GITLAB_TOKEN-unset}|${CARGO_MANIFEST_DIR-unset}`; the test first asserts that its own process has CARGO_MANIFEST_DIR; expect `p|unset|unset|unset`), `helper_cwd_is_home` (Username=$(pwd) == HOME; without HOME -> \"/\"), `helper_path_has_no_relative_entries` (PATH \":rel:<absolute tool dirs>\"; HOME/rel/tool and HOME/tool are scripts that touch HOME/marker; the helper runs `tool` before answering; the marker stays absent) and `#[cfg(target_os = \"linux\")] helper_stderr_is_null` (Username=$(readlink /proc/self/fd/2) -> \"/dev/null\"). Stubs first: `run_helper` returns Err(\"stub\"). GREEN: `run_helper_blocking(program, server, env, cwd, timeout)` building `Command::new(program).arg(\"get\").env_clear().envs(env).current_dir(cwd)` with stdin piped (the server is written, then closed), stdout piped and `stderr(Stdio::null())`, 3 spawn retries on `ErrorKind::ExecutableFileBusy` (10 ms apart), stdout read to EOF, wait, then the JSON parse; the async `run_helper` runs it on a std::thread and returns over `tokio::sync::oneshot`. Planted: (a) drop env_clear -> helper_env_is_allow_listed red; (b) give the child the unfiltered PATH -> helper_path_has_no_relative_entries red; (c) drop current_dir -> helper_cwd_is_home red; (d) stderr inherited -> helper_stderr_is_null red.",
          "id": "M4c-1.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib oci::creds:: && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M4c-1.T2"
          ],
          "files": [
            "crates/pin-core/src/oci/creds.rs"
          ],
          "forbidden": [
            "joining the reader thread",
            "libc or any new dependency (process-group kill is out, D72)",
            "returning stdout text in errors"
          ],
          "goal": "RED: unix creds.rs tests `helper_exit_1_is_reason_only` (stdout carries SECRET-VALUE; reason == `exit status 1`), `helper_not_found_reason` (exit 1 with stdout `credentials not found in native keychain` -> reason `not found`), `helper_timeout` (`sleep 5`, timeout 200 ms -> `timed out after 0.2s`, elapsed < 2 s although the forked `sleep` keeps stdout open), `helper_stdout_capped` (100 KiB -> `output over 64 KiB`), `helper_bad_output_reason_is_fixed` (`{\"ServerURL\":1,\"Secret\":\"SECRET-VALUE\"}`, `not json SECRET-VALUE`, `{\"Username\":\"u\"}` and `[\"SECRET-VALUE\"]` -> exactly `output is not credentials JSON`) and `helper_empty_secret` (-> `empty Secret`). GREEN: the bounded run of design §6.5: the reader thread sends its capped result over `std::sync::mpsc`; the runner waits with `recv_timeout(deadline − now)` and never joins the reader; on timeout or cap overflow it kills and waits the child and detaches the reader; after EOF a try_wait loop runs until the deadline; the JSON is read as serde_json::Value with the fixed reasons; the async wrapper maps a dropped oneshot sender to `helper failed` and wraps the receive in `tokio::time::timeout(timeout + 1 s)`. Planted: (a) join the reader before returning -> helper_timeout red (about 5 s); (b) append serde's error text to the reason -> helper_bad_output_reason_is_fixed red; (c) treat every exit 1 as `exit status 1` -> helper_not_found_reason red. Then run the gate.",
          "id": "M4c-1.T3"
        }
      ]
    },
    {
      "acceptance": [
        "the within-file order is credHelpers[host] > repo-path auths > credsStore > host auths, and a store miss falls through",
        "a helper runs only after a challenge, once per (helper, server) per run, also under concurrency and across repositories of one host",
        "the (host, repo) memo emits one creds line under concurrency too",
        "stdin is the server (`https://index.docker.io/v1/` for docker.io)",
        "every failure is a debug line plus a fall-through",
        "the runtime thread is never blocked",
        "README says helpers are read and how they are isolated",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M4c-1"
      ],
      "goal": "Credential helpers in the lookup: credHelpers[host] and credsStore via docker-credential-<name> get, memoised per (helper, server) (~320 lines).",
      "id": "M4c-2",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --lib oci::",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/src/oci/registry.rs"
          ],
          "forbidden": [
            "running a helper outside a lookup (eagerly at load)",
            "helpers for unchallenged hosts"
          ],
          "goal": "RED: creds.rs lookup tests (unix): `credhelpers_beats_repo_path_auths`, `repo_path_auths_beats_credsstore`, `credsstore_miss_falls_through_to_host_auths`, `helper_runs_once_per_server` (credsStore; a counter file; lookups for 4 different repositories on one host, 2 sequential and 2 joined -> 1 run), `creds_line_once_under_concurrency` (2 joined lookups of one (host, repo) that reach a helper -> exactly 1 creds line), `helper_not_found_on_path_smoke` (PATH \":rel/bin:<absolute empty dir>\"; trace has `not found on PATH (absolute directories only)`; a smoke test only: that relative dirs are never probed is proven by helper_program_probes_absolute_dirs_only), `helper_invalid_name_never_runs`, `helper_failure_output_not_logged` (trace lines contain no SECRET-VALUE); each asserts `Found.source` (e.g. `T3 {path} credsStore -> docker-credential-x`). GREEN: steps 1 and 3 in Creds::lookup; the per-(helper, server) memo `Arc<std::sync::Mutex<HashMap<(String, String), Arc<tokio::sync::OnceCell<Option<HostCreds>>>>>>` (guard dropped before `.await`); the helper debug lines; `Creds::with_helper_timeout`. Planted: (a) helper memo keyed per (host, repo) -> helper_runs_once_per_server red; (b) the (host, repo) memo as check-then-insert without OnceCell -> creds_line_once_under_concurrency red.",
          "id": "M4c-2.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-core --all-features --test registry_hosts && ! grep -rn 'used from M4c-2' crates/pin-core/src && ! grep -n 'are not read yet' README.md && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M4c-2.T1"
          ],
          "files": [
            "crates/pin-core/tests/registry_hosts.rs",
            "crates/pin-core/src/oci/registry.rs",
            "crates/pin-core/src/oci/creds.rs",
            "crates/pin-core/src/run.rs",
            "README.md"
          ],
          "forbidden": [
            "spec edits"
          ],
          "goal": "RED: registry_hosts.rs `credsstore_helper_end_to_end` (unix: a Basic challenge; the helper's credentials are sent; the unchallenged host's helper never runs, checked with a marker file). GREEN: whatever wiring is missing; remove the `used from M4c-2` marks. README Per-host logins: the helper paragraph (absolute PATH dirs only, a reduced environment and HOME as cwd, 30 s, output never logged, grandchildren not killed on timeout, store-miss fall-through deviating from Docker); remove \"Credential helpers (credsStore, credHelpers) are not read yet\" and any \"(coming in this release)\" mark. Then run the gate.",
          "id": "M4c-2.T2"
        }
      ]
    },
    {
      "acceptance": [
        "the repo key `image-paths` and the repeatable `--image-path` (appended and de-duplicated) reach Selection.image_paths for gitlab-ci",
        "an invalid path exits 2 with `invalid path \"<p>\": <reason>` in the repo-file error format, or with the origin --image-path",
        "the global file rejects it (plugins table is repo-only, unchanged)",
        "config show prints `plugins.gitlab-ci.image-paths = [...]`",
        "an end-to-end run pins a component default only when configured",
        "README has the component recipe",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M1",
        "M2"
      ],
      "goal": "Toolkit image-paths wiring: [plugins.gitlab-ci] image-paths, --image-path, config show, README recipe (~250 lines).",
      "id": "M5b",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --lib && cargo test -p pin-toolkit --test config_layers --test cli",
          "create": [],
          "dependsOn": [],
          "files": [
            "crates/pin-toolkit/src/config/mod.rs",
            "crates/pin-toolkit/src/config/repo.rs",
            "crates/pin-toolkit/src/cli.rs",
            "crates/pin-toolkit/src/show.rs",
            "crates/pin-toolkit/tests/config_layers.rs",
            "crates/pin-toolkit/tests/cli.rs"
          ],
          "forbidden": [
            "a global-file or env form",
            "parsing paths in the toolkit (use pin-core's parser)"
          ],
          "goal": "RED: config tests. config_layers.rs `image_paths_repo_and_cli_append` (repo [\"a.b\"] plus `--image-path c.*` -> [\"a.b\", \"c.*\"]; repeating \"a.b\" is de-duplicated). `image_paths_invalid_is_fatal` (repo \"a..b\" -> Fatal containing `plugins.gitlab-ci.image-paths: invalid path \"a..b\": empty segment`; `--image-path 'im*ge'` -> the `\"*\" must be a whole segment` text). show: the `gitlab_ci_defaults()` helper in tests/cli.rs and the show.rs expectations gain `plugins.gitlab-ci.image-paths = []` after `ignore` (reason: a new key in config show). cli `cli_flags_map_to_layer` row. Stubs first: the new fields exist unwired. GREEN: `GitlabCiTable.image_paths` (kebab), `PluginLayer.image_paths` (concat plus de-dup, like ignore), cli `Opts.image_path: Vec<String>` (`--image-path`, global) into plugins[\"gitlab-ci\"], validation via `pin_core::plugin::ImagePaths::parse_all` at load, and the show line.",
          "id": "M5b.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --test image_paths",
          "create": [
            "crates/pin-toolkit/tests/image_paths.rs"
          ],
          "dependsOn": [
            "M5b.T1"
          ],
          "files": [
            "crates/pin-toolkit/src/enable.rs",
            "crates/pin-toolkit/tests/image_paths.rs"
          ],
          "forbidden": [
            "snapshot changes"
          ],
          "goal": "RED: new tests/image_paths.rs (`#![cfg(feature = \"gitlab-ci\")]`, run_tuned with support::fakes): `component_default_pinned_via_repo_key` (templates/x.yml with a spec header plus a job; `.pin-toolkit.toml` files glob covering templates/ and `image-paths = [\"spec.inputs.image.default\"]` -> the default gets `@sha256:`, exit 0); `component_default_pinned_via_flag`; `component_default_untouched_by_default`; `image_path_invalid_exit_2`. GREEN: enable::selection fills `Selection.image_paths` from `eff.plugins[\"gitlab-ci\"].image_paths`. Planted: leave image_paths empty in selection -> the first two tests red.",
          "id": "M5b.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && grep -q 'image-paths' README.md && grep -q -- '--image-path' README.md && bash scripts/check-readme-anchors.sh && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M5b.T2"
          ],
          "files": [
            "README.md"
          ],
          "forbidden": [
            "spec edits"
          ],
          "goal": "README: `### Pinning image inputs (image-paths)` under Plugin: gitlab-ci (the author recipe `spec.inputs.image.default`, the consumer recipe `include.*.inputs.image`, a warning against `spec.inputs.*.default`, \"pinning a default changes it for every consumer\", the syntax and `*` = one key or index segment, every YAML document, kind image, a built-in location keeps its own kind); the Configuration key row; the option row `--image-path <PATH>`. Then run the gate.",
          "id": "M5b.T3"
        }
      ]
    },
    {
      "acceptance": [
        "`--debug` or `PIN_TOOLKIT_DEBUG=1|true` turn the lines on (prefix `pin-toolkit: debug: `)",
        "a bad PIN_TOOLKIT_DEBUG exits 2",
        "no debug line appears without them",
        "stdout is byte-identical with and without debug",
        "with every credential source holding a SECRET-VALUE marker (env, config auth/password/identitytoken, the az acr login entry, helper Secret, token body, refresh-token form, GitLab tokens) nothing secret or base64-encoded reaches stdout or stderr, and helper stdout and stderr never appear",
        "`main_with` streams lines live",
        "README documents --debug, PIN_TOOLKIT_DEBUG, rate limits and the --concurrency hint",
        "gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M5b",
        "M4c-2"
      ],
      "goal": "Toolkit --debug / PIN_TOOLKIT_DEBUG wiring (live stderr in the binary, collected in execute), end-to-end leak tests, README Debugging and Rate limits (~310 lines).",
      "id": "M5a",
      "tasks": [
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --lib config:: && cargo test -p pin-toolkit --lib cli:: && cargo test -p pin-toolkit --test debug",
          "create": [
            "crates/pin-toolkit/tests/debug.rs"
          ],
          "dependsOn": [],
          "files": [
            "crates/pin-toolkit/src/lib.rs",
            "crates/pin-toolkit/src/cli.rs",
            "crates/pin-toolkit/src/config/env.rs",
            "crates/pin-toolkit/tests/debug.rs"
          ],
          "forbidden": [
            "a config-file key for debug",
            "printing debug to stdout",
            "changing main.rs (main_with owns Live)"
          ],
          "goal": "RED: env.rs rows (`PIN_TOOLKIT_DEBUG` known; `maybe` -> the existing boolean error), a cli row (`--debug`), and new tests/debug.rs (`#![cfg(feature = \"gitlab-ci\")]`): `debug_off_by_default` (no `debug:` in stderr), `debug_flag_prints_http_lines` (a fake registry; stderr contains `pin-toolkit: debug: http HEAD`), `debug_env_equals_flag`, `debug_bad_env_exit_2`, `stdout_identical_with_debug`. Stubs first: `execute_with` ignores `debug`. GREEN: `Opts.debug`; DEBUG in KNOWN_VARS (not a Layer field and not in config show); `pub async fn execute_with(p, tune, debug: DebugOut) -> Output` with `enum DebugOut { Collect, Live }`; `execute = execute_with(.., Collect)`; collected lines go first in Output.stderr; `renv.net.trace` is set before `tune`; `main_with` uses Live (writes to io::stderr per line and ignores errors). Planted: lines on stdout -> stdout_identical_with_debug red.",
          "id": "M5a.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && cargo test -p pin-toolkit --test debug --test cli --test credentials",
          "create": [],
          "dependsOn": [
            "M5a.T1"
          ],
          "files": [
            "crates/pin-toolkit/tests/debug.rs"
          ],
          "forbidden": [
            "weakening a marker check",
            "touching pin-core except to fix a found leak (report it)"
          ],
          "goal": "RED: tests/debug.rs. `debug_leaks_no_secret` (design §5: GITLAB_TOKEN, CI_JOB_TOKEN, DOCKERHUB_USER/TOKEN, GITHUB_TOKEN, a bound GitLab token, config.json auth = base64 of `u:auth-SECRET-VALUE-9`, password, the az acr login entry with identitytoken `SECRET-VALUE-ACR` (its refresh POST), a credsStore helper Secret and token bodies, all marked SECRET-VALUE; a 401 -> token -> 429 -> 200 flow with FakeClock through tune; assert no `SECRET-VALUE` and no planted base64 in stdout or stderr, and stderr contains `http `, `retry `, `creds `). `helper_output_never_reaches_output` (unix: the helper prints `SECRET-VALUE-H` on stdout and `HELPER-STDERR-MARK` on stderr and exits 1; neither appears in Output; stderr contains `helper docker-credential-`). `cwd_helper_never_runs` (unix smoke: the helper only in the repo dir, PATH with an empty entry; marker absent; in-process the OS cwd is the crate dir, so this cannot catch probing of the OS cwd, which helper_program_probes_absolute_dirs_only covers). These are expected to pass at once if M3r–M4c-2 hold, so the RED is the plant: log `Found.creds` Debug with redaction removed -> debug_leaks_no_secret red. GREEN: fix whatever leaks.",
          "id": "M5a.T2"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && grep -q 'PIN_TOOLKIT_DEBUG' README.md && grep -q -- '--debug' README.md && bash scripts/check-readme-anchors.sh && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M5a.T2"
          ],
          "files": [
            "README.md"
          ],
          "forbidden": [
            "spec edits"
          ],
          "goal": "README: `## Debugging (--debug)` (the line kinds with one example each, what is never printed, the http line shows the request URL before redirects, live on stderr, stdout unchanged); `### Rate limits` (D64 numbers, final error unchanged, the worst-case wait, lower --concurrency for strict registries); option row `--debug`; Environment row `PIN_TOOLKIT_DEBUG`. Then run the gate.",
          "id": "M5a.T3"
        }
      ]
    },
    {
      "acceptance": [
        "README Install starts with the minimal Home Manager example (`programs.pin-toolkit.enable = true;`, settings optional), and a `## Usage in a repo` quick start follows Install",
        "the spec states the D62 rule explicitly (display relative to the cwd, globs, ignore and config relative to the git root), plus the schema (`[walk]`, `image-paths`, concurrency 4, env GITIGNORE/DEBUG), the credential tier table, the redirect and origin rules, helper hardening, the token key and the debug allow-list",
        "§12 has D62–D72 with the texts from design §9",
        "§14.1 has the design §10 items",
        "§14 marks Hub rate-limit handling done",
        "anchors check and gate.sh green"
      ],
      "branch": "milestone",
      "dependsOn": [
        "M5a"
      ],
      "goal": "Close-out: README Home Manager minimal example and \"Usage in a repo\", spec §6.3/§6.6/§6.7/§7/§14, decisions D62–D72, §14.1 carry-overs (~270 lines).",
      "id": "M6",
      "tasks": [
        {
          "check": "grep -q 'programs.pin-toolkit.enable = true;' README.md && grep -q '^## Usage in a repo' README.md && bash scripts/check-readme-anchors.sh",
          "create": [],
          "dependsOn": [],
          "files": [
            "README.md"
          ],
          "forbidden": [
            "changing the HM module"
          ],
          "goal": "README: the minimal HM example first, then the existing full one (\"settings are optional\"); `## Usage in a repo` (cd + `pin-toolkit --dry-run`; `pin-toolkit` + git diff; CI `pin-toolkit --check`; optional .pin-toolkit.toml with files, ignore and image-paths; `--debug` when a login fails).",
          "id": "M6.T1"
        },
        {
          "check": "export CARGO_HOME=\"$(git rev-parse --path-format=absolute --git-common-dir)/../.cargo-home\" PATH=\"/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH\" && [ \"$(grep -cE '^\\| D(6[2-9]|7[0-2]) \\|' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md)\" = 11 ] && grep -q 'REGISTRY_AUTH_FILE' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md && bash scripts/gate.sh",
          "create": [],
          "dependsOn": [
            "M6.T1"
          ],
          "files": [
            "docs/superpowers/specs/2026-11-09-pin-toolkit-design.md"
          ],
          "forbidden": [
            "renumbering existing D-rows",
            "editing rows ≤ D61"
          ],
          "goal": "Spec: §6.3 as built (walk start, --repo-root, gitignore opt-out, the ignored-directory edge, the D62 rule in words); the §6.6 options list (+ --repo-root, --no-gitignore, --image-path, --debug); §6.7 (credential lookups and helper results memoised per run; per-host cooldown); §7.1 schema and env list; §7.2 secrets row -> the tier table; §7.3 (redirect and origin rules, helper isolation, token key, debug allow-list); §14 Hub rate-limit item -> done (D64); §12 rows D62–D72 copied from design §9; §14.1 items from design §10. Then run the gate.",
          "id": "M6.T2"
        }
      ]
    }
  ]
}
```

</details>
