# Plan: v1e2a-local-sources

<!-- task-router plan v1. Edit only checkboxes; change the plan with amend_plan. -->

Request: build V1e-2a of `docs/plans/v1e2-outline.md` (row V1e-2a, §2, decisions D640–D669): local sources read from
git objects with `gix`, offline. Spec: V `docs/superpowers/specs/2026-11-12-variable-resolution-design.md` §5.3
(`ProjectEnv.sources`, `group_dirs`, `Source::Local`, `git::read_at`, l.862–936), §5.4 step 2b (l.976–1000), §6.1
"Sources", "File host", "A local source qualifies", "A local source is read at the include's ref", L2 `<local>`
(l.1464–1564), §9 `[plugins.gitlab-ci.sources]` (l.2113–2121), §10 (units `git::read_at`, follow phase; properties;
planted list l.2260 ff.; coverage gap), VD39, VD40, VD43, VD48, VD49, VD50, VD57, VD59, VD62, VD66, VD74, R12, R13,
R8.3-1, S21, S31–S33, S41, S42, S43, S53, S64, row 74; P `docs/superpowers/specs/2026-11-12-projects-policy-design.md`
§6.1, §9.2 (l.1433–1456), §11.6; main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §12 D182, D480,
D511, D537, D593, D606, D609, §14.1 (V1e-1a l.2334, V1e-1b l.2351, M-G l.2361); owner notes
`.superpowers/sdd/2026-11-12-variables/notes.md` l.38; `.superpowers/sdd/2026-11-12-variables/git-lib-eval.md`.

Main's brief (2026-12-10, `plan-v1e2-outline`):
- Scope = V §15.1 row 12; M-G D606/D609: only `ProjectEnv.group_dirs` (listed trusted folders) are trusted sibling
  folders; the V1e-1b `sources` code (local paths "not read until V1e-2", S27's repository-layer error) and the owner's
  decisions apply.
- Security review scope: local file reads, symlinks, ownership, git dir trust via the D182 seam, `gix` on hostile
  repositories. Lanes ≤ 6 tasks, disjoint files, private targets; `check:` grep-only; disk tight, GATE at joins only.
- `gix` vs shell-out: owner question only if needed (§L L1); both options stay cheap to switch (D642).

Branch and review status:
- Branch `v1e2a`, worktree `/home/pallon/projects/pin-ci-images/.worktrees/v1e2a`, from `main` after V1e-1c's merge.
  **BA = that merge commit, named at T0** (never `merge-base`, D343). Planned against `4728b9ed`; T0 corrects §A.2.
- Review dir `$RD = /home/pallon/projects/pin-ci-images/.superpowers/sdd/<T0 date>-v1e2a/` (not committed).
- Plan review: pending (§P).

Invariants (as V1e-1c §Invariants, with these values):
- GATE: `cd <wt> && export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/home/pallon/projects/pin-ci-images/.worktrees/.target-<name> CARGO_HOME=/home/pallon/projects/pin-ci-images/.cargo-home PATH=/nix/store/3f0kf75lwkxwi4ikm8fn95aqjmjb91vg-rust-1.95.0/bin:$PATH && bash scripts/gate.sh`,
  `<name>` = `v1e2a` (serial) or `v1e2a-<lane>`. NIX: `XDG_CACHE_HOME=/home/pallon/projects/pin-ci-images/.tmp/nixcache bash scripts/nix-check.sh --fallback`
  (includes the `deny` flake check, `nix/checks.nix:394`). STATIC: `XDG_CACHE_HOME=… nix build .#pin-toolkit-static --no-link`
  (`flake.nix:22`). DENY: `nix develop -c cargo deny check` (devShell has `cargo-deny`, `flake.nix:42`).
- **Disk** (81 GB free at planning; a target is 20–40 GB): at most **two** targets at once. The serial target is deleted
  before each Fork and rebuilt after the Join; before a Fork `df --output=avail -BG /home/pallon/projects/pin-ci-images | tail -1`
  must show ≥ 45 GB per lane opened. STATIC uses `/nix/store` only (no target).
- TC `<f>` = `cargo test -p pin-core --all-features -- <f> && cargo clippy -p pin-core --all-targets --all-features -- -D warnings`;
  TG, TT as V1e-1b (pin-gitlab-ci, pin-toolkit; `INSTA_UPDATE=no`). One commit per task, `git -c commit.gpgsign=false commit`,
  message `V1e2a.Tn: <summary>`, body `red seen: <test>: <failure>` and `planted: <what> -> <test> red seen`, plus the
  task's `check:` and `verify:` commands. Gates after `git add -N crates docs nix`.
- SNAP0: no `.snap` modified or deleted vs BA except those T0 lists (expected none); new ones only with prefix `local_`;
  no `.snap.new`. GOLD0: `git diff --quiet "$BA" -- crates/pin-toolkit/tests/follow_base.rs 'crates/pin-toolkit/tests/snapshots/follow_base__*'`
  (2a adds no key). DRIFT1 as V1e-1b. CARGO0: `git diff --quiet "$T3" -- Cargo.lock '*Cargo.toml'` from T3 on (only T3
  changes them; before T3 against BA). SPEC0 `git diff --quiet "$BA" -- docs/superpowers` until T39. OPT0 = SNAP0 &&
  GOLD0 && DRIFT1 && CARGO0.
- RED first against a typed wrong stub (no `todo!`); existing tests are preserved — the only permitted changes are named
  in the task that makes them (T17, T21). Build-up allowance as D337: `// build-up: V1e2a.Tn`; T37 checks none is left.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; git repositories for tests are built in process with the fixture
  builder (T4, `gix`, no `git` binary); never `/tmp`. Network: wiremock only.
- Layering: pin-core stays generic (`follow.rs` vocabulary only: "local copy", "checkout"); `gix` only in
  `crates/pin-core/src/git/read_at.rs` (R13, D642); discovery, ownership (D182 seam) and path resolution in the toolkit.
- Size ≤ 50 production lines per task (else split with a letter suffix). Hostile-input bounds as release `if`s, never
  `debug_assert` (D506). Every review-fix task gets a spot check by a fresh read-only subagent.
- Lanes ≤ 6 tasks; each lane owns its files (§B.3) and ends with TC ''/TT '' for its crates.

## V1e-2a: local sources, offline (≈ 900 production lines, ≈ 2 600 test lines; 42 tasks, 21 with production code) (branch: v1e2a; depends: V1e-1c merged, BA)

Acceptance:
- S21, S31, S32, S33, S41, S42 (with its default variant, D511), S43 (local-copy variant), S53 (default and
  `--api-includes`), S64, row 74; V §10 properties (bytes unchanged incl. working tree, VD43 order, P5); every §E and
  §G.2 plant seen red.
- A default run makes no network request (S63 holds over every new fixture); local reads need no switch (VD66: they are
  not remote reads).
- DENY and STATIC green at T3 and T37; release binary size delta recorded (R13: ≈ +860 KB expected).
- OPT0 at every commit; GATE, NIX, DRIFT green at the joins and T37; no build-up marker left.

### Lane 0 — base and scaffold (serial; worktree `v1e2a`; target `.target-v1e2a`)

- [ ] V1e2a.T0: Base and inventory. Record BA (main after V1e-1c's merge); GATE and NIX at BA into `$RD/base.md`; run every
  §A.3 grep and correct §A.2 in place, ending with a line starting `A.2 verified at BA (`; list every existing test or
  fixture where a run repository or a child of a listed group folder has an origin some include of the run names
  (`support::origin(` calls, group fixtures): expected none; each found one joins SNAP0's list with its expected change;
  count `EffSources {` and `ProjectEnv {` literals without `..` (each joins T1/T2's `files:`); record the current `gix`
  release, its MSRV (≤ 1.95), free disk, and the release binary size (`cargo build --release -p pin-toolkit`, stripped).
  No production code.
  files: docs/plans/v1e2a-local-sources.md · verify: GATE · check: `grep -q '^A.2 verified at BA (' docs/plans/v1e2a-local-sources.md` · depends: —
- [ ] V1e2a.T1: pin-core vocabulary and stubs (D640, D641, D651; §F.1, §F.2). `git.rs`: `mod read_at;` with the
  backend-neutral types `Located`, `GitReadError`, `Miss`, `Unusable` and the caps (always compiled, no `gix`);
  `follow.rs`: `LocalKind`, `LocalCopy`, `LocalRefusal`, `LocalCopies` (`set_entry`, `push_auto`, `entry`,
  `candidates` as typed wrong stubs: no-op, `None`, empty), `Via::Local`, the crate-private trait `Locate`;
  `plugin.rs`: `ProjectEnv.local: LocalCopies` (Default empty); `admit_as` gains the arm `Via::Local => admit(env, e)`
  (build-up, T21 replaces it); toolkit `project_env.rs` `build` (the `ProjectEnv` literal without `..`, as V1e-1b H1):
  `local: LocalCopies::default()`. Doc tests `local_copies_are_public`, `locate_is_crate_private`
  (`compile_fail,E0603`). Behaviour unchanged. Size ≈ 50.
  files: crates/pin-core/src/{git.rs,git/read_at.rs,follow.rs,plugin.rs}, crates/pin-toolkit/src/project_env.rs · verify: TC follow && TC git && TT project_env && OPT0 · check: `grep -q 'pub struct LocalCopies' crates/pin-core/src/follow.rs` · depends: T0
- [ ] V1e2a.T1b: `LocalCopies` for real (D647, D651; §F.2): `set_entry` (key parsed, ASCII-lowercased; first wins),
  `push_auto` (caller order kept), `entry`, `candidates(host, project)` (`host_key` equal, project case-insensitive,
  source order: `Run` before `Group`, then push order). RED (`follow.rs` tests): `local_entry_case_insensitive`,
  `local_candidates_host_must_match`, `local_candidates_run_before_group`, property `local_candidates_order_kept`
  (∀ shuffled pushes within a kind: candidates = the kind-stable sort). Stub: T1's. Planted: `candidates` ignores the
  host → `local_candidates_host_must_match` red. Size ≈ 30.
  files: crates/pin-core/src/follow.rs · verify: TC local_ && OPT0 · check: `grep -q 'fn local_candidates_run_before_group' crates/pin-core/src/follow.rs` · depends: T1
- [ ] V1e2a.T2: Toolkit scaffold (D647, D649; §F.5, §F.7). `config/mod.rs`: `Layer.dir: Option<PathBuf>` (the
  canonical folder of the file a global or group layer came from), `EffSources.bases: BTreeMap<String, PathBuf>`
  (folded key → folder of the file whose trusted entry won; filled by the fold); `config/value.rs`: `pub fn
  local_dir(written, base, home) -> PathBuf` typed wrong stub (returns `base`); new `src/local.rs` with `RunCandidates`,
  `GroupScan`, `copies(..) -> LocalCopies` stubs (empty); `project_env::build` takes `local: LocalCopies` (lib.rs:504
  passes `LocalCopies::default()`). Size ≈ 45.
  files: crates/pin-toolkit/src/{config/mod.rs,config/value.rs,local.rs,lib.rs,project_env.rs} · verify: TT config && TT project_env && OPT0 · check: `grep -q 'pub fn local_dir' crates/pin-toolkit/src/config/value.rs` · depends: T1b
- [ ] V1e2a.T3: The `gix` dependency and its acceptance (D642, D657; R13; §L L1). Workspace `gix = { version = "<T0's>",
  default-features = false, features = ["sha1"] }`; pin-core `gix = { workspace = true, optional = true }`, feature
  `local = ["dep:gix"]`, enabled by pin-toolkit's normal and dev dependency; `deny.toml` `allow` gains `"Zlib"`
  (l.12). `git/read_at.rs`: `open` for real behind `#[cfg(feature = "local")]` — exactly `dir` (`open_path_as_is`),
  isolated (no env, no system/global config, includes off), `git_dir` and `promisor` recorded. RED: `open_exact_dir_only`
  (a subfolder of a checkout → `NotFound(NoCheckout)`), `open_no_git_entry`, `open_isolated_ignores_global_config`
  (a `$HOME/.gitconfig` canary under `.tmp` named through the builder's env map, never the process env). Fails fast:
  DENY and STATIC run here; if STATIC fails, stop and report (§L L1). The only task that changes Cargo files; the commit
  body records crates added, the stripped size delta and the `gix` version. Size ≈ 45.
  files: Cargo.toml, Cargo.lock, crates/pin-core/Cargo.toml, crates/pin-toolkit/Cargo.toml, deny.toml, crates/pin-core/src/git/read_at.rs · verify: TC open_ && DENY && NIX && STATIC · check: `grep -q '"Zlib"' deny.toml` · depends: T1b

**Fork A** (orchestrator; disk rule): delete the serial target; open lanes G and O from the T3 commit.

### Lane G — reading git objects (`.worktrees/v1e2a-g`; ∥ O; T4–T9; legs G1 T4–T6, G2 T7–T9)

- [ ] V1e2a.T4: Fixture builder (D659; §G.1). `pin_core::test_support::repo` (feature `test-support` + `local`):
  `Repo::init(dir)`, `blob`, `tree`, `commit`, `tag` (lightweight, annotated, tag-of-tag), `branch`, `remote_ref`,
  `origin_head(symref)`, `pack_refs`, `config(section.key, value)`, `remove_object`, `worktree(dir)` (a `.git` file with
  `gitdir:` and `commondir`), `origin(url)`, `working_file` (an uncommitted file). Test-only code; its own tests
  `builder_round_trip` (a built commit's tree is read back with `gix`). No production code.
  files: crates/pin-core/src/test_support.rs, crates/pin-core/src/test_support/repo.rs · verify: TC builder_ && OPT0 · check: `grep -q 'fn builder_round_trip' crates/pin-core/src/test_support/repo.rs` · depends: T3
- [ ] V1e2a.T5: `locate` ref order and ref names (D644; VD50). `refs/tags/R` → `refs/remotes/origin/R` → `refs/heads/R`
  → R as 40-hex; R validated as a ref name component (no `..`, no leading `-` or `/`, no control byte, ≤ 255 bytes; else
  `NotFound(NoRef)`); no revspecs. RED (`read_at.rs` tests): `locate_tag_before_branch`, `locate_remote_before_head`,
  `locate_sha_last`, `locate_revspec_refused` (`main~1`, `HEAD`, short SHA), `locate_ref_traversal_refused`
  (`../../config`, `-x`, `a\nb`), property `locate_ref_order` (∀ subsets of {tag, remote, head, sha} present: the first
  in VD50's order wins; `Located.refname` names it). Stub: `NotFound(NoRef)`. Planted: heads before remotes →
  `locate_ref_order` red. Size ≈ 45.
  files: crates/pin-core/src/git/read_at.rs · verify: TC locate_ && OPT0 · check: `grep -q 'fn locate_ref_order' crates/pin-core/src/git/read_at.rs` · depends: T4
- [ ] V1e2a.T6: Default ref, peeling, layouts (D644). No ref → `refs/remotes/origin/HEAD` (symbolic, followed ≤
  `SYMREF_DEPTH` = 5, else `NotFound(NoRef)`); annotated tags and tag-of-tag peeled to a commit (a tag of a tree or
  blob → `NotFound(NoRef)`); packed refs; a worktree `.git` file (its `commondir`). RED: `locate_origin_head`,
  `locate_symref_loop_no_ref`, `locate_annotated_tag_peeled`, `locate_tag_of_blob_no_ref`, `locate_packed_refs`,
  `locate_worktree_commondir`. Size ≈ 35.
  files: crates/pin-core/src/git/read_at.rs · verify: TC locate_ && OPT0 · check: `grep -q 'fn locate_symref_loop_no_ref' crates/pin-core/src/git/read_at.rs` · depends: T5
- [ ] V1e2a.T7: Unusable repositories (D643; VD50, S42). Before `gix` opens anything, the git dir's `config` (for a
  worktree the common dir's) is read capped (`read_capped`, `git.rs:208`) and parsed by `extensions(text)` (pure):
  `extensions.refStorage` other than `files` → `Reftable`; `extensions.objectFormat = sha256` → `Sha256`; a missing
  object (commit, tree or blob header) → `LacksObject { promisor }` (`promisor`: `extensions.partialClone` or any
  `remote.*.promisor = true`); any other open error → `Unusable(Open)`. RED: `extensions_detected` (table: key case,
  quotes, sections, comments), `unusable_reftable`, `unusable_sha256`, `unusable_missing_blob_partial`,
  `unusable_missing_commit_not_partial`, `unusable_worktree_common_config`. Planted: skip the `refStorage` check →
  `unusable_reftable` red (`gix` reports `NotFound`, the silent miss of the evaluation). Size ≈ 45.
  files: crates/pin-core/src/git/read_at.rs, crates/pin-core/src/git.rs (`read_capped` → `pub(crate)`) · verify: TC unusable_ && TC extensions_ && OPT0 · check: `grep -q 'fn unusable_reftable' crates/pin-core/src/git/read_at.rs` · depends: T6
- [ ] V1e2a.T8: Tree walk, entries, caps, blob (D645; VD57). `locate` walks the path itself: one leading `/` dropped,
  components non-empty, not `.` or `..`, ≤ `MAX_COMPONENTS` = 64; each tree's header size ≤ `TREE_CAP` (8 MiB) before it
  is decoded; the last entry must be a regular blob (`Blob`, `BlobExecutable`): a link, a submodule or a tree →
  `NotFound(NotRegular)`; a missing name → `NotFound(NoFile)`; the blob's header size > `BLOB_CAP` (1 MiB) → `TooLarge`.
  `blob` decodes ≤ `BLOB_CAP`, UTF-8 or `NotUtf8`. `read_at` = `open` + `locate` + `blob`. RED: `locate_path_components`,
  `locate_symlink_entry_refused`, `locate_submodule_entry_refused`, `locate_tree_entry_refused`, `locate_blob_cap_by_header`,
  `blob_not_utf8`, property `read_at_ignores_working_tree` (∀ edits to the working file and the index: the text equals the
  committed blob). Planted: read the working file when the tree lookup fails → `read_at_ignores_working_tree` red.
  Size ≈ 50.
  files: crates/pin-core/src/git/read_at.rs · verify: TC locate_ && TC read_at_ && TC blob_ && OPT0 · check: `grep -q 'fn read_at_ignores_working_tree' crates/pin-core/src/git/read_at.rs` · depends: T7
- [ ] V1e2a.T9: Hostile repositories (D642, D653; §G.2 S8). RED: `hostile_config_runs_nothing` (`core.fsmonitor`,
  `core.hooksPath` + hooks, `filter.*.process`, `diff.*.textconv`, `core.sshCommand`, `uploadpack.packObjectsHook`
  each pointing at a script that writes a canary under `.tmp`: no canary after `read_at`), `hostile_include_not_followed`
  (`include.path` to a file that sets `extensions.refStorage = reftable`: still usable), `hostile_alternates_bounded`
  (an `objects/info/alternates` loop and an entry outside the repository: `read_at` returns within the test's time bound,
  reads only objects), `hostile_huge_packed_refs` (100 000 refs: `locate` within the bound), `hostile_deep_trees`
  (65 components → `NotFound(NoFile)` before any decode past 64). Test-only unless a red needs a guard (then ≤ 20 lines in
  `read_at.rs`, named in the commit). Planted: open with `gix::open` defaults (non-isolated) →
  `hostile_include_not_followed` or `open_isolated_ignores_global_config` red.
  files: crates/pin-core/src/git/read_at.rs · verify: TC hostile_ && OPT0 · check: `grep -q 'fn hostile_config_runs_nothing' crates/pin-core/src/git/read_at.rs` · depends: T8

Lane G ends with TC ''.

### Lane O — discovery and ownership in the toolkit (`.worktrees/v1e2a-o`; ∥ G; T10–T15; legs O1 T10–T12, O2 T13–T15)

- [ ] V1e2a.T10: `sources` local path base (D649; V §9 l.2116). `local_dir`: absolute as written; `~/…` against the
  canonical `$HOME` (`group::canonical_home`, as `trusted-groups`); else joined to `base` lexically (no I/O). The global
  and group loaders set `Layer.dir`; the fold fills `EffSources.bases` from the layer whose trusted entry wins. RED:
  `local_dir_forms` (`/srv/x`, `~/x`, `../x`, `x/./y`), `sources_base_global_file_dir`, `sources_base_nearest_group_wins`.
  Stub: T2's. Size ≈ 35.
  files: crates/pin-toolkit/src/config/{value.rs,mod.rs,global.rs,group.rs} · verify: TT local_dir && TT sources_base && OPT0 · check: `grep -q 'fn sources_base_nearest_group_wins' crates/pin-toolkit/src/config/mod.rs` · depends: T2
- [ ] V1e2a.T11: Ownership (D648; VD49, D182). `local::owned(p, dir)`: the directory entry, its `.git` entry and, behind
  a `.git` file, the gitdir and common dir (`git::linked_git_dirs(dir, |d| config::git_trusted(p, d))`) all pass
  `config::git_trusted` (current user or root; `symlink_metadata`, links not followed; the `Process::owner_check` seam);
  `local::listed_child(dir, listed)`: `dir`'s parent is one of the run's canonical `trusted-groups` entries
  (`RunConfig.trusted_groups`, `config/mod.rs:1568`). RED (`local.rs` tests, seam): `owned_all_entries`,
  `owned_dir_foreign`, `owned_git_foreign`, `owned_linked_gitdir_foreign`, `owned_symlinked_git_is_link_owner`,
  `listed_child_direct_only` (a grandchild and a child of an unlisted folder below a listed one: false; D609). Planted:
  check only `.git` → `owned_dir_foreign` red. Size ≈ 40.
  files: crates/pin-toolkit/src/local.rs · verify: TT owned_ && TT listed_child && OPT0 · check: `grep -q 'fn owned_linked_gitdir_foreign' crates/pin-toolkit/src/local.rs` · depends: T2
- [ ] V1e2a.T12: Run repositories (D647). `run_candidates(p, roots)`: every project root with a `.git` entry
  (`config::git_entry`); origin read for matching only (`git::origin(root, |_| true)`: capped, the trust decision is
  `owned`, not the read; D648); host `host_key`, path `ProjectPath::parse` (unparseable → no candidate); `shown` =
  `term::escape(clip(walk::shown(cwd, root), TEXT_MAX))`; `foreign` = `!owned && !listed_child`; sorted by root. RED:
  `run_candidates_by_origin`, `run_candidates_skip_loose_and_unparseable`, `run_candidate_foreign_marked`,
  `run_candidate_shown_escaped` (a root named with ESC and LF), property `run_candidates_order_independent`. Size ≈ 40.
  files: crates/pin-toolkit/src/local.rs · verify: TT run_candidate && OPT0 · check: `grep -q 'fn run_candidates_order_independent' crates/pin-toolkit/src/local.rs` · depends: T11
- [ ] V1e2a.T13: Children of listed group folders (D647; D606, D609, D537; S33). `GroupScan::children(p, cwd, folder)`:
  scanned once per run per folder (cache), direct entries only, `symlink_metadata` a directory (a symlink is skipped),
  with a `.git` entry; at most `GROUP_SCAN_MAX` = 2048 entries in name order (more → one `verbose` note naming the folder
  and the count, the rest ignored); each child as T12 (origin, `shown`, `foreign`; a child of a listed folder is never
  `foreign`, D648). Only `ProjectEnv.group_dirs` folders are scanned (empty in CI by default, PD33). RED:
  `group_children_direct_only`, `group_children_symlink_skipped`, `group_children_unlisted_folder_never_scanned` (a chain
  folder below a listed one, D609), `group_children_cap_note`, `group_children_scanned_once` (a counter in the cache).
  Planted: follow symlinks (`metadata`) → `group_children_symlink_skipped` red. Size ≈ 45.
  files: crates/pin-toolkit/src/local.rs · verify: TT group_children && OPT0 · check: `grep -q 'fn group_children_unlisted_folder_never_scanned' crates/pin-toolkit/src/local.rs` · depends: T12
- [ ] V1e2a.T14: Qualification of a `sources` path (D650; VD48, R8.3-1). `entry_verdict(p, key, written, base, listed)`:
  `local_dir`, `canonicalize` (missing → `NotCheckout`), a `.git` entry, origin path equal to `key` (case-insensitive;
  host any: it becomes the file host, D652), else `NotCheckout`; `!owned && !listed_child` → `Foreign`; `Ok` carries
  `kind: Sources`, `shown` empty (never printed). RED: `sources_path_checkout_ok`, `sources_path_wrong_origin`,
  `sources_path_no_git`, `sources_path_missing_dir`, `sources_path_foreign`, `sources_path_relative_to_its_file`.
  Planted: skip the origin comparison → `sources_path_wrong_origin` red. Size ≈ 40.
  files: crates/pin-toolkit/src/local.rs · verify: TT sources_path && OPT0 · check: `grep -q 'fn sources_path_wrong_origin' crates/pin-toolkit/src/local.rs` · depends: T13, T10
- [ ] V1e2a.T15: Wiring (D640). `local::copies(p, cwd, run, scan, env_group_dirs, listed, eff_sources) -> LocalCopies`:
  each trusted-slot `SourceValue::Local` entry → `set_entry` with its verdict; run candidates, then each group folder's
  children (innermost first, D529) → `push_auto`. `lib.rs` computes `RunCandidates` once from `prepared` and one
  `GroupScan` per run, passes `copies(..)` to `project_env::build` (l.504). No behaviour change yet: pin-core's route
  reads `env.local` only from T17. RED (`project_env.rs` tests): `build_local_copies_wired`,
  `build_local_repo_slot_never_set` (a repository-slot `Local` cannot occur, S27; asserted by construction),
  `copies_group_innermost_first`. Size ≈ 40.
  files: crates/pin-toolkit/src/{local.rs,lib.rs,project_env.rs} · verify: TT build_local && TT copies_ && OPT0 · check: `grep -q 'fn build_local_copies_wired' crates/pin-toolkit/src/project_env.rs` · depends: T14

Lane O ends with TT '' && TC follow.

**Join A** (orchestrator): merge G, then O into `v1e2a`; GATE, DRIFT, NIX; remove `.worktrees/v1e2a-{g,o}`, their
branches and targets; rebuild the serial target.

### Serial F — the follow phase reads local copies (worktree `v1e2a`; T16–T21; legs F1 T16–T18, F2 T19–T21)

- [ ] V1e2a.T16: `Ctx` reads local copies (D653; VD43). `Ctx` implements `Locate`: one `git::read_at::Repo` per
  canonical directory per run (memo), `locate` memoised by (dir, ref as written, file); `Ctx::local_file(copy, located)`
  memoised by (dir, blob id): `blob`'s text or `NotRead::Unreadable(TOO_LARGE | NOT_UTF8)`. Without feature `local`:
  `Locate` answers `NotFound(NoCheckout)`. RED (`run/remote.rs` tests): `ctx_repo_opened_once`, `ctx_locate_memo`,
  `ctx_local_file_too_large`. Size ≈ 45.
  files: crates/pin-core/src/run.rs, crates/pin-core/src/run/remote.rs · verify: TC ctx_ && OPT0 · check: `grep -q 'fn ctx_repo_opened_once' crates/pin-core/src/run/remote.rs` · depends: Join A
- [ ] V1e2a.T17: Route source (1), a `sources` path (D650, D651, D658; S32, S64). `route(env, loc, e, in_followed_file)`
  (§F.3): a local entry → its verdict: `NotCheckout` → warning `entry_not_checkout` (class `follow`), `Foreign` →
  `entry_foreign` (class `trust`), then the next source; `Ok(copy)` → `locate` → `Read::Local`; a miss → `<local>` and
  the next source; `LOCAL_LATER` removed; a URL entry as V1e-1b (used → wins over local copies; passed over → next
  source). Permitted change (D658): `follow.rs` `route_local_passed_over` (V1e-1b T4) asserts the D650 warning instead of
  `LOCAL_LATER`. `Routed` gains `warns`, `local`; `route` takes `loc: &dyn Locate` (its caller `routed` passes `ctx`,
  and emits `warns` through `Ctx::warn_local_once(class, text)`, deduplicated by text). RED: `route_local_entry_read`,
  `route_local_entry_not_checkout_warns`, `route_local_entry_foreign_trust`, `route_local_entry_miss_then_api`,
  `route_url_used_wins_over_copies`, `route_url_off_then_copies`. Planted: skip the verdict (read any `Ok`-less entry)
  → `route_local_entry_not_checkout_warns` red. Size ≈ 50 (split T17b for the `Ctx` plumbing if over).
  files: crates/pin-core/src/{follow.rs,run.rs,run/pass/follow.rs} · verify: TC route_ && OPT0 · check: `grep -q 'fn route_local_entry_not_checkout_warns' crates/pin-core/src/follow.rs` · depends: T16
- [ ] V1e2a.T18: Route sources (2) and (3) (D651; VD39, VD49, S41). After source (1), `env.local.candidates(want host,
  want project)`: a `foreign` candidate → one `trust` warning per directory (`foreign_copy(shown)`) and `<local>` if it
  is the first miss; else `locate`: hit → `Read::Local`, miss → `<local>` (first only) and the next candidate; then (4)
  `admit`. RED: `route_run_repo_before_group`, `route_candidate_other_host_skipped`, `route_foreign_candidate_warns_next`,
  `route_listed_child_read`, property `route_local_hit_never_api` (∀ envs with `api_includes` on and a hitting candidate:
  `Via::Local`). Planted: (2) before (1) — a candidate before a used URL entry → `route_url_used_wins_over_copies` red;
  API before candidates → `route_local_hit_never_api` red. Size ≈ 45.
  files: crates/pin-core/src/follow.rs · verify: TC route_ && OPT0 · check: `grep -q 'fn route_local_hit_never_api' crates/pin-core/src/follow.rs` · depends: T17
- [ ] V1e2a.T19: `<local>` in every reason (D654; V §6.1 L2, S42, V1e-1c D500). `admit_with(env, e, local)`; the texts
  `not_read_off`, `invalid_path`, `moved`, `not_allowed`, `not_allowed_for` take `<local>`, and the consts keep their
  `no local copy` values (`NOT_READ_OFF == not_read_off(NO_LOCAL_COPY)`); the phase rewrites a read's
  `no local copy; …` tail with the want's `<local>` (`relocal`, §F.4). RED: `local_reason_first_miss`,
  `local_reason_none_tried_is_no_local_copy`, `local_reason_sources_names_entry` (never the directory, R8.3-1),
  `local_reason_dir_escaped`, property `local_reason_closed_set` (∀ generated miss sequences: `<local>` ∈ §F.6's forms,
  and `no local copy` iff no candidate was tried), `consts_equal_no_local_copy_forms`. Planted: report the last miss →
  `local_reason_first_miss` red. Size ≈ 45.
  files: crates/pin-core/src/follow.rs, crates/pin-core/src/run/pass/follow.rs · verify: TC local_reason && TC consts_ && OPT0 · check: `grep -q 'fn local_reason_closed_set' crates/pin-core/src/follow.rs` · depends: T18
- [ ] V1e2a.T20: The phase reads through local copies (D652, D653, D655; VD59 rev. 5, row 74, VD45). A `Read::Local`
  takes a slot of the one slot set (≤ 150 for all routes) by its address's `file_key`; the batch reads it with
  `ctx.local_file`; `insert_as(key, scope, read_as = a.external(), …)` with `a` = the origin address
  (`Admitted::local`, §F.3); `via` = `Local`, `copies: BTreeMap<FileId, LocalCopy>`; the note `read_local(…)` once per
  (label, text). RED (phase tests, builder repos + one wiremock): `phase_local_file_host_is_origin_host` (row 74 unit:
  the nested want's alternative names the origin host; with `--api-includes` its request goes there only),
  `phase_local_takes_slot` (100 local + 100 API wants → 150 reads, one limit warning), `phase_local_and_api_one_file`
  (the same address through both routes → one followed file), `phase_local_note_dir_ref_commit`,
  `phase_local_bytes_unchanged` (the checkout's files, index and refs hash equal before and after). Planted: `read_as` =
  the written key → `phase_local_file_host_is_origin_host` red; a local read without a slot →
  `phase_local_takes_slot` red. Size ≈ 50.
  files: crates/pin-core/src/run/pass/follow.rs, crates/pin-core/src/follow.rs (`Admitted::local`) · verify: TC phase_local && OPT0 · check: `grep -q 'fn phase_local_file_host_is_origin_host' crates/pin-core/src/run/pass/follow.rs` · depends: T19
- [ ] V1e2a.T21: Same copy for a nested include (D652; V §6.1 "fetched the same way"). A want of a locally read file
  whose alternative names that file's (host, project, ref) is located in the same copy without a new lookup (`routed`'s
  `Via::Local` arm); a miss there goes through `route`. Permitted changes (D658): `tests/sources_config.rs`
  `global_local_path_noted_not_read` (V1e-1b T30) becomes `global_local_path_not_a_checkout` (the canary folder: the S32
  warning, the next source decides, the canary in no output, no file under it read but `.git` probes), and V1e-1c's
  `tests/anyway_residuals.rs` `local_reason_is_no_local_copy` drops its `LOCAL_LATER` clause (§N). RED:
  `phase_nested_local_same_copy`, `phase_nested_project_other_copy_by_origin`. Size ≈ 25.
  files: crates/pin-core/src/run/pass/follow.rs, crates/pin-toolkit/tests/{sources_config.rs,anyway_residuals.rs} · verify: TC phase_nested && `cargo test -p pin-toolkit --test sources_config` && `cargo test -p pin-toolkit --test anyway_residuals` && OPT0 · check: `grep -q 'fn phase_nested_local_same_copy' crates/pin-core/src/run/pass/follow.rs` · depends: T20

GATE, DRIFT, NIX after T21 (the behaviour change lands here).

### Serial — first end-to-end runs and reviews

- [ ] V1e2a.T22: S21 end to end (VD39 (2), D651). New `tests/local_sources.rs` with a scene helper (builder repos
  under `.tmp`, `support::run_group`): group folder with `app` and `lib` (origin `https://gitlab.example.com/teama/ci-lib.git`),
  `app` includes `{project: teama/ci-lib, file: build.yml}`; run over the folder: `lib` read at `refs/remotes/origin/HEAD`;
  the `TAG` row `skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))`; GitLab log empty; `-v` note
  `include teama/ci-lib:build.yml is read from the local copy lib at refs/remotes/origin/HEAD (<c>)` (c from the
  builder). `s21_with_api_includes_still_local`. Test-only. Planted: API before run repositories (route order) →
  `s21_group_follow` red (a request).
  files: crates/pin-toolkit/tests/local_sources.rs · verify: `cargo test -p pin-toolkit --test local_sources` && OPT0 · check: `grep -q 'fn s21_group_follow' crates/pin-toolkit/tests/local_sources.rs` · depends: T21
- [ ] V1e2a.T23: Properties (V §10). In `tests/local_sources.rs`: `local_default_no_request` (∀ local fixture of this
  file, default variant: no GitLab request; S63 extended), `local_checkouts_bytes_unchanged` (∀ run: every file of every
  checkout read, working tree, index and `.git` refs, hash-equal before and after; also with `--update`),
  `local_group_order_independent` (VD43: ∀ permutations of the group folder's repository names: equal stdout and JSON),
  `p5_group_folder_equals_inside_app` (rows of `app` run from the group folder = run inside `app`, S33's shape). Planted:
  followed files marked `in_run` (written) → `local_checkouts_bytes_unchanged` red.
  files: crates/pin-toolkit/tests/local_sources.rs · verify: `cargo test -p pin-toolkit --test local_sources` && OPT0 · check: `grep -q 'fn local_checkouts_bytes_unchanged' crates/pin-toolkit/tests/local_sources.rs` · depends: T22
- [ ] V1e2a.T24: CHECKPOINT REVIEW (fresh read-only subagent, `review` card): diff `BA..HEAD` against §C–§F, §E. Output
  `$RD/checkpoint-1.md`; fixes `T24a…` (RED first, spot check each), decisions from D660.
  files: — · verify: review file exists, verdict line · check: — · depends: T23
- [ ] V1e2a.T25: SECURITY REVIEW (∥ T24; Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`).
  Scope: §G.2 S1–S14; local file reads (what can be read, by whom, at which ref); symlinks (candidate folders, `.git`
  entries, tree entries, `sources` paths, `trusted-groups` entries); ownership and git dir trust through the D182 seam
  (TOCTOU between `owned` and `open`); `gix` on hostile repositories (config, includes, alternates, refs, packs, sizes);
  `<dir>` and entry texts in every sink; file host of local reads; the guard over locally read text. Output
  `$RD/security-review-1.md`; fixes `T25a…` (RED first, spot check each).
  files: — · verify: review file exists, verdict line · check: — · depends: T23

**Fork B** (orchestrator; after T23 and every T24x/T25x fix; disk rule: two lanes at a time, A1 ∥ A2, then A3 ∥ A4;
the serial target is deleted first): test-only lanes; each owns one new
test file; repositories are built at run time (no committed fixture folders); helpers live in the lane's file
(`tests/support/mod.rs` untouched). Lane control §G.3.

### Lane A1 — refs and unusable copies (`.worktrees/v1e2a-a1`; `tests/local_refs.rs`; T26–T28)

- [ ] V1e2a.T26: S31. Trusted group file `"teama/ci-lib" = "../lib"` (D593's group local path); tag `v1` at c1 holds
  `TAG_READER: echo $TAG` in `build.yml`, the working tree and `HEAD` do not; `app` includes `{project: teama/ci-lib,
  ref: v1, file: build.yml}`: `skipped ($TAG is also used at teama/ci-lib@v1:build.yml:3 (script))`; `-v` note names
  `sources entry teama/ci-lib (group config)`, `refs/tags/v1` and c1 (no directory, R8.3-1). Planted: read the working
  tree (or `HEAD`) instead of the ref → `s31_local_at_ref` red (pinned).
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn s31_local_at_ref' crates/pin-toolkit/tests/local_refs.rs` · depends: Fork B
- [ ] V1e2a.T27: S42 and its default variant (D511, D643, D654). A sibling with `extensions.refStorage = reftable`, one
  with the blob removed and a promisor remote, one without the ref: with `--api-includes` one Files API request each;
  default: `skipped (include <label> is not read (local copy <dir> uses reftable; api-includes = false))` (resp.
  `lacks an object (partial clone)`, `has no v1`), the same text in the `-v` note and the JSON reason, never
  `no local copy`. Planted: `<local>` = `no local copy` for an unusable copy → `s42_default_names_copy` red.
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn s42_default_names_copy' crates/pin-toolkit/tests/local_refs.rs` · depends: T26
- [ ] V1e2a.T28: S43's local-copy variant (VD54) and caps. A sibling's `build.yml` whose alias expansion exceeds the node
  budget: `could not be read (too large)`, its pipeline's uses skipped; a blob over 1 MiB: the same, no API request
  (`local_blob_over_cap_no_fallback`). Planted: skip `external_ok` for local reads → `s43_local_too_large` red.
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn s43_local_too_large' crates/pin-toolkit/tests/local_refs.rs` · depends: T27

### Lane A2 — qualification and trust (`.worktrees/v1e2a-a2`; `tests/local_trust.rs`; T29–T31)

- [ ] V1e2a.T29: S32 (VD48, R8.3-1). Global `"teama/ci-lib" = "<dir>"`, the directory's origin `teama/other`: warning
  `sources entry teama/ci-lib (global config): not a checkout of teama/ci-lib` (the directory in no output); with
  `--api-includes` one request; default: the warning, no request, S22's default row. Planted: skip the origin check →
  `s32_wrong_origin_not_read` red (no request, no warning).
  files: crates/pin-toolkit/tests/local_trust.rs · verify: `cargo test -p pin-toolkit --test local_trust` && OPT0 · check: `grep -q 'fn s32_wrong_origin_not_read' crates/pin-toolkit/tests/local_trust.rs` · depends: Fork B
- [ ] V1e2a.T30: S41 (VD49, D648; `support::run_group_seamed`). A run repository `lib` whose `.git` the seam reports
  foreign, outside any listed folder: `trust` warning `local copy lib is owned by another user; it is not read`, with
  `--api-includes` the API asked; the same checkout as a child of a listed folder: read, no warning; a `sources` path to
  a foreign checkout: `sources entry … : owned by another user`. Planted: accept a foreign checkout outside the listed
  folders → `s41_foreign_outside_not_read` red.
  files: crates/pin-toolkit/tests/local_trust.rs · verify: `cargo test -p pin-toolkit --test local_trust` && OPT0 · check: `grep -q 'fn s41_foreign_outside_not_read' crates/pin-toolkit/tests/local_trust.rs` · depends: T29
- [ ] V1e2a.T31: S64 (VD66, D651). Global URL entry `"teama/ci-lib" = "https://gitlab.example.com/teama/ci-lib"` and a
  sibling in the listed group folder: default → the note `… is not used (api-sources = false)`, the sibling read, no
  request; `--api-sources` → one request to `gitlab.example.com`, the sibling not read (no read note). Planted: use the URL
  with `api-sources` off → `s64_default_reads_sibling` red.
  files: crates/pin-toolkit/tests/local_trust.rs · verify: `cargo test -p pin-toolkit --test local_trust` && OPT0 · check: `grep -q 'fn s64_default_reads_sibling' crates/pin-toolkit/tests/local_trust.rs` · depends: T30

### Lane A3 — file host, guard, hostile folders (`.worktrees/v1e2a-a3`; `tests/local_host.rs`; T32–T34)

- [ ] V1e2a.T32: S53 and row 74 (VD59 rev. 5, D652). Fixture `file-host-local-copy` built at run time: origin
  `https://evil.example.com/a/p.git`, repository `gitlab-hosts = ["evil.example.com"]`, primary `gitlab.example.com`
  (global `[hosts]`), global `"teama/ci-lib" = "<checkout>"` whose origin is `gitlab.example.com/teama/ci-lib`; its
  `vars.yml` at `origin/HEAD` includes `{project: teama/shared, file: x.yml}`; wiremock for both hosts. `--api-includes`:
  `vars.yml` from the checkout, the nested request to `gitlab.example.com` only, none to `evil`; default: no request to
  either, the nested include `is not read (no local copy; api-includes = false)`. Planted: the include's host as the
  local file's host → `s53_nested_to_origin_host` red (`evil` gets the request).
  files: crates/pin-toolkit/tests/local_host.rs · verify: `cargo test -p pin-toolkit --test local_host` && OPT0 · check: `grep -q 'fn s53_nested_to_origin_host' crates/pin-toolkit/tests/local_host.rs` · depends: Fork B
- [ ] V1e2a.T33: Guard and texts through local reads (VD47, VD62, R8.3-1, D654). A sibling's followed texts carry
  `glpat-secret` in values, names and image hosts (`:443`, case, trailing dot): `assert_no_marker` on default, `-v`,
  `--debug`, `--json`, `--check`, `--update` (`guard_local_markers_every_sink`); a sibling folder named with ESC and LF:
  every sink shows the escaped form (`local_dir_escaped_every_sink`); a `sources` path's directory in no output
  (`sources_path_dir_never_printed`, `config show` excepted). Planted: treat locally read files as run files →
  `guard_local_markers_every_sink` red.
  files: crates/pin-toolkit/tests/local_host.rs · verify: `cargo test -p pin-toolkit --test local_host` && OPT0 · check: `grep -q 'fn guard_local_markers_every_sink' crates/pin-toolkit/tests/local_host.rs` · depends: T32
- [ ] V1e2a.T34: Hostile folders end to end (§G.2 S4, S8). In a listed group folder: a symlink child to a checkout of
  `teama/ci-lib` (skipped), a child whose `.git` is a symlink to a foreign `.git` (seam: link owner, read only if the
  link is the user's: the D182 rule), a checkout whose `build.yml` is a tree symlink entry (`has no file`), a checkout
  with an `alternates` loop (bounded); none reads outside the checkout's objects, each `<local>` as §F.6. Planted:
  `metadata` instead of `symlink_metadata` in the scan → `hostile_symlink_child_skipped` red.
  files: crates/pin-toolkit/tests/local_host.rs · verify: `cargo test -p pin-toolkit --test local_host` && OPT0 · check: `grep -q 'fn hostile_symlink_child_skipped' crates/pin-toolkit/tests/local_host.rs` · depends: T33

### Lane A4 — group folders (`.worktrees/v1e2a-a4`; `tests/local_group.rs`; T35–T36)

- [ ] V1e2a.T35: S33 (VD39 (3), M1). S21's folder in `trusted-groups`, run inside `app` only: same rows as S21; `lib`
  read from the group folder; no API request; with `--config F` (D537) the same. Planted: siblings only among run
  repositories → `s33_sibling_from_group_folder` red (not read).
  files: crates/pin-toolkit/tests/local_group.rs · verify: `cargo test -p pin-toolkit --test local_group` && OPT0 · check: `grep -q 'fn s33_sibling_from_group_folder' crates/pin-toolkit/tests/local_group.rs` · depends: Fork B
- [ ] V1e2a.T36: Listed folders only (D606, D609, PD33). Nested entries `["<g>", "<g>/x/sub"]`: children of `<g>` and of
  `<g>/x/sub` are siblings, children of the unlisted `<g>/x` are not (`only_listed_folders_children`); a checkout two
  levels below a listed folder is not one (`grandchild_not_sibling`); `CI=true` without a named global config: no group
  sibling, a global `sources` path still read (`ci_no_group_siblings`). Planted: scan every chain folder →
  `only_listed_folders_children` red.
  files: crates/pin-toolkit/tests/local_group.rs · verify: `cargo test -p pin-toolkit --test local_group` && OPT0 · check: `grep -q 'fn only_listed_folders_children' crates/pin-toolkit/tests/local_group.rs` · depends: T35

**Join B** (orchestrator): merge A1–A4 in order; GATE, DRIFT, NIX; remove the lane worktrees, branches and targets.

### Serial close

- [ ] V1e2a.T37: ACCEPTANCE SWEEP. Re-plant every §E and §G.2 plant (one at a time, scratch branch), red seen, reverted;
  GATE NIX DRIFT DENY STATIC OPT0 SPEC0; no `build-up: V1e2a` marker; visibility greps (`gix::` only in
  `crates/pin-core/src/git/read_at.rs` and `test_support/repo.rs`; `pub(crate) fn route`; `pub(crate) trait Locate`);
  `assert_no_marker` ≥ 1 per test of `tests/local_*.rs` that reads a followed file; release size delta recorded; every box
  ticked; log `$RD/acceptance-1.md`.
  files: docs/plans/v1e2a-local-sources.md (boxes) · verify: GATE && NIX && DENY && STATIC && OPT0 && SPEC0 · check: `! grep -q '^|.*\[ \]' docs/plans/v1e2a-local-sources.md` · depends: Join B
- [ ] V1e2a.T38: README. "Behaviour changes (V1e-2a)" (§D); "Project sources" (local paths: global and trusted group
  files, the base folder, `~/`; what qualifies; ownership; siblings only in listed folders; refs and the default branch;
  unusable copies; `<local>` texts; the file host of a local copy); Security (what a local read can read; symlinks;
  ownership vs git's `safe.directory`; run repositories are trusted as the run is). RED: `tests/readme_keys.rs`
  `readme_behaviour_changes_v1e2a`; `scripts/check-readme-anchors.sh`.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && bash scripts/check-readme-anchors.sh · check: `grep -q 'Behaviour changes (V1e-2a)' README.md` · depends: T37
- [ ] V1e2a.T39: CLOSE-OUT. Main spec §12 rows D640–D659 (+ D660–D669 used); §14.1 "V1e-2a close-out" (built; deviations
  D641 (`locate`/`blob` beside `read_at`), D648 (D182's predicate, listed-child exception), D651 (`LocalCopies`
  beside the V1e-1b slot pair instead of V §5.3's single map), D654 (`<dir>` of a `sources` path), D643/D645 texts;
  carry-overs to V1e-2b: `check-upstream`, N1 widening per the owner); V §15.1 row 12 "V1e-2a built"; V §10 coverage
  gap ticked for STATIC; outline `docs/plans/v1e2-outline.md` §1 ticked. SPEC0 ends here.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1e2-outline.md · verify: TT readme_keys · check: `grep -q 'V1e-2a close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T38
- [ ] V1e2a.T40: FINAL REVIEW (Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`): `BA..HEAD`
  against this plan, the spec rows of §E and main's brief. Output `$RD/final-review-1.md`; fixes `T40a…` (RED first,
  spot check each).
  files: — · verify: verdict approve · check: — · depends: T39

## Design notes (not router tasks; read first)

### §A Motivation

**A.1 Requirement.** Followed includes (V1e-1) are read today only over the GitLab API (`api-includes`,
`api-sources`), both off by default, so a default run skips every variable use of a pipeline with a `project:` or
`component:` include. The owner's model (V §6.1, VD39) is local first: the checkout the user already has — a
`[plugins.gitlab-ci.sources]` path in the user's own global or trusted group config, another repository of the same run,
or a sibling checkout directly in a listed trusted folder — read at the include's ref from git objects (VD40), never from
the working tree (VD57). A checkout qualifies only when it is a checkout of that project (VD48) and the user's own or in
a listed trusted folder (VD49). A file read from a checkout keeps that checkout's origin host as its file host (VD59 rev.
5), so a repository cannot choose where nested addresses go. All of this is offline: no switch (VD66).

**A.2 Touch points at `4728b9ed`** (T0 corrects at BA).
- pin-core `src/git.rs`: `origin` l.119 (trusted closure, D182), `linked_git_dirs` l.168, `read_capped` l.208,
  `origin_url` l.260, tests l.291; `GIT_FILE_CAP` l.107; Files API cap `gitlab/files_api.rs` `MAX_FILE` l.10 (1 MiB).
- `src/follow.rs`: `Slot` l.62, `Source` l.69 (`Local { path }` l.71), `SourceEntry` l.77, `Sources` l.87, `entry` l.105,
  `Via` l.116, `Admitted` l.178–211, `NotRead` l.214, `admit` l.230, `admit_as` l.236, `same_source` l.245, `admit_on`
  l.268, `Routed` l.302, `route` l.313 (`LOCAL_LATER` arm l.333), `in_resolve_set` l.369, texts l.380–483
  (`NOT_READ_OFF` l.380, `INVALID_PATH` l.381, `MOVED` l.382, `not_allowed` l.411, `not_allowed_for` l.416, `LOCAL_LATER`
  l.448), doc tests l.124–176 (`sources_types_are_public` constructs `Source::Local { path }`: unchanged, D651).
- `src/run/pass/follow.rs`: `phase` l.41–224 (routing l.102 and l.123, slot l.131, read l.140–145, `insert_as` l.166–171,
  `MOVED` rewrite l.192), `routed` l.228–252, `not_read` l.321, `NOTE_PREFIX` l.337, `unread_notes` l.346; tests l.385 ff.
- `src/files.rs`: `insert` l.275, `insert_as` l.298, `push` l.322. `src/run/remote.rs`: `file_key` l.14, `gitlab_file`
  l.27, `read_file` l.39. `src/run.rs`: `Ctx` (files memo), `warn_follow_once` l.929, `note_follow_once` l.945, `note_follow_text_once` l.956.
- `src/plugin.rs`: `ProjectEnv` l.343–375 (`group_dirs` l.373, D606 doc), `Default` l.377–395.
- pin-core `Cargo.toml` features l.8–15; `src/test_support.rs`.
- pin-toolkit `src/project_env.rs` `build` l.22–46, `core_sources` l.52, `insert` l.77, test `build_local_path_kept_unread`
  l.204; `src/lib.rs` `prepared` l.427–490, `project_env::build` call l.504 (`group_dirs` from `Loaded` l.498–502);
  `src/projects.rs` `Project::new` l.51 (origin through `git_trusted`); `src/config/mod.rs` `EffSources` l.923, `slot_of`
  l.931, `Loaded` l.1056, `RunConfig.trusted_groups` l.1568 (canonical), `load_run` l.1604, `owner_of` l.1703,
  `git_entry` l.1779, `git_trusted` l.1787, `git_dir_trusted` l.1795; `src/config/value.rs` `SourceValue` l.189,
  `source_value` l.203; `src/config/global.rs` `sources` l.179, l.473; `src/config/group.rs` `~/` l.205,
  `canonical_home`.
- tests: `tests/support/mod.rs` `run_group` l.165, `run_group_seamed` l.180, `origin` l.371, `StubOpts` l.718,
  `run_stub_with` l.729, `assert_no_marker` l.826; `tests/sources_config.rs` `global_local_path_noted_not_read` l.948;
  V1e-1c `tests/anyway_residuals.rs` `local_reason_is_no_local_copy` (on `v1e1c`).
- `deny.toml` l.12; `flake.nix` l.22 (`pin-toolkit-static`), l.42 (devShell `cargo-deny`); `nix/checks.nix` l.394 (`deny`).

**A.3 Greps T0 runs** (each must hit): `grep -n 'return passed(LOCAL_LATER)' crates/pin-core/src/follow.rs`;
`grep -n 'pub group_dirs' crates/pin-core/src/plugin.rs`; `grep -n 'pub fn linked_git_dirs' crates/pin-core/src/git.rs`;
`grep -n 'fn read_capped' crates/pin-core/src/git.rs`; `grep -n 'pub fn git_trusted' crates/pin-toolkit/src/config/mod.rs`;
`grep -n 'pub trusted_groups: Vec<PathBuf>' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'project_env::build(' crates/pin-toolkit/src/lib.rs`;
`grep -n 'pub struct EffSources' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'Local(String)' crates/pin-toolkit/src/config/value.rs`;
`grep -n 'fn global_local_path_noted_not_read' crates/pin-toolkit/tests/sources_config.rs`; `grep -n 'allow = ' deny.toml`;
`grep -n 'pin-toolkit-static' flake.nix`; `grep -rn 'sources' crates/pin-toolkit/src/config/group.rs` (where the group
schema reads `[plugins.gitlab-ci.sources]`; T10's file); `grep -rn 'gix' Cargo.lock` (expected: none).

**A.4 Consumers of the new state.** `ProjectEnv.local` → `follow::route` only. `git::read_at` → `Ctx`'s `Locate` and
`local_file` only. `Layer.dir`, `EffSources.bases` → `local::copies` only. `LocalCopy.shown` → `<local>` texts, the
foreign warning and the read note only.

### §B Approach

**B.1 Data flow.** config layers → `Layer.dir` → fold `EffSources { repo, trusted, bases }` → toolkit `local::copies`
(per project: trusted `Local` entries → `entry_verdict`; run candidates once per run; listed group folders' children
once per folder) → `ProjectEnv.local` → follow phase: `routed` → `route` (§F.3): (1) entry (URL as V1e-1b, or local
verdict → `locate`), (2)/(3) candidates (`locate`), (4) `admit_with(<local>)` → one slot set, one memo, one charge →
batch read (`gitlab_file` or `local_file`) → `insert_as(written key, origin address)` → the model (keys unchanged) →
guard (by file id, unchanged) → step 7 (aliases unchanged).

**B.2 Why here.** Discovery needs the toolkit's `Process` (the D182 owner seam, the cwd for `shown`, `trusted-groups`),
so it stays in the toolkit and pin-core receives verdicts (D640). The source order is a follow-phase concern next to
V1e-1b's `route`. Reading objects is the one `gix` module (R13). The plugin is unchanged: it writes addresses; the
address read (`insert_as`, D476) carries the origin host, which is the whole of row 74.

**B.3 Lane file ownership.**

| Lane | Files (exclusive) |
|---|---|
| 0 | pin-core `git.rs`, `git/read_at.rs` (types, `open`), `follow.rs` (vocabulary, T1b; `admit_as` arm), `plugin.rs`; Cargo files, `deny.toml`; toolkit `config/{mod,value}.rs` (fields, stub), `local.rs` (stubs), `lib.rs`, `project_env.rs` (T1's default field, T2's parameter) |
| G | pin-core `git/read_at.rs`, `git.rs` (`read_capped` visibility, T7), `test_support.rs`, `test_support/repo.rs` |
| O | toolkit `local.rs`, `config/{value,mod,global,group}.rs`, `lib.rs`, `project_env.rs` |
| serial F | pin-core `follow.rs`, `run.rs`, `run/remote.rs`, `run/pass/follow.rs`; toolkit tests `sources_config.rs`, `anyway_residuals.rs` (permitted changes, T21) |
| serial | `tests/local_sources.rs` |
| A1–A4 | `tests/local_refs.rs`, `tests/local_trust.rs`, `tests/local_host.rs`, `tests/local_group.rs` |
| close | README, `tests/readme_keys.rs`, specs, outline |

### §C Decisions (D640–D659; overflow D660–D669)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D640 | The toolkit discovers and qualifies local copies (ownership through the D182 seam, `shown` from the cwd) and hands pin-core a `LocalCopies` index in `ProjectEnv.local`; pin-core routes and reads | the owner seam and the cwd live in `Process`; pin-core stays generic and pure over its inputs (V §3) | discovery in pin-core: needs `Process::owner_check` and the cwd; a lazy trait object in `ProjectEnv`: breaks its derives and test equality |
| D641 | `git::read_at` = `open` + `locate` (ref, commit, tree walk, entry mode, object presence and size; no blob read) + `blob`; V §5.3's `read_at(dir, ref, path)` kept as their composition | the phase must know "not found / unusable" while routing (to try the next source) but take a request slot before reading bytes (D504, D653) | reading the blob while routing: reads past the limit |
| D642 | `gix` only in `git/read_at.rs`, behind pin-core feature `local`; its API names no `gix` type (ids as 40-hex `String`); isolated open of exactly the directory (no env, no system/global config, no includes) | R13; a shell-out backend replaces one file (§L L1); isolation is what makes a hostile `.git/config` inert | `gix::open` defaults (reads env and global config); `gix` types in `follow.rs` (couples the phase to the backend) |
| D643 | Unusable = `extensions.refStorage` ≠ `files` (reftable), `extensions.objectFormat = sha256`, a missing object (`lacks an object (partial clone)` when a promisor is configured, else `lacks an object`), or another open error (`cannot be opened`); detected by our capped parse of the config before `gix` opens | VD50; the evaluation: `gix` misses reftable refs silently; `read_capped` is the existing bounded reader | trusting `gix`'s errors (silent miss); one text for every missing object (misnames a shallow clone) |
| D644 | Ref order VD50 exactly; a ref is a validated name component (no `..`, no leading `-` or `/`, no control byte, ≤ 255 bytes) or a 40-hex SHA; no ref → `refs/remotes/origin/HEAD`, symbolic refs ≤ 5 hops; tags peeled to a commit | VD50; ref text comes from repository and followed files | revspecs (`gix` `revision`, +0.7 MB; VD50 says none) |
| D645 | `locate` walks trees itself: ≤ 64 components, no `.`/`..`/empty, one leading `/` dropped; each tree ≤ 8 MiB and the blob ≤ 1 MiB by header before decoding; only regular blobs; a missing or non-regular entry is `has no file <file> at <ref>` (next source); an oversized blob or non-UTF-8 text is `could not be read (too large | not UTF-8)` (no other source) | bounds decoding of hostile objects; a symlink or submodule is not the file GitLab includes; size and encoding fail as the API path does (VD54) | `lookup_entry_by_path` (decodes trees without a cap); falling back to the API after `too large` (the API's cap is the same) |
| D646 | `<local>` and note texts as §F.6 (exact) | V §6.1 L2's list plus the two cases it does not name (missing file, open error) | — |
| D647 | Candidates: (2) every run project with a `.git` entry, by its origin (read for matching only); (3) direct children of each `ProjectEnv.group_dirs` folder, directories by `symlink_metadata` (symlinks skipped), with a `.git` entry, ≤ 2 048 per folder in name order, scanned once per run; order Run (by root) then Group (innermost folder first, children by name) | VD39; D606/D609 (listed folders only); determinism (VD43); bounded I/O | scanning every chain folder (D609 forbids); following symlinks (a link in a trusted folder could point anywhere) |
| D648 | Owned = the directory entry, its `.git` and every git dir behind a `.git` file pass `config::git_trusted` (current user or root, D182 seam, links not followed). Not owned → accepted only as a direct child of a listed `trusted-groups` folder; else not read: an automatic candidate gives a `trust` warning, a `sources` path the `owned by another user` warning | D182's reasoning holds (no non-root user can plant a root-owned checkout; container checkouts are root's); D606/D609 define the trusted folders | VD49's literal uid = euid (refuses root-owned container checkouts; §L L3); "anywhere inside a listed folder" (an archive below a listed folder, D606) |
| D649 | A `sources` local path is absolute, `~/…` (the canonical `$HOME`, as `trusted-groups`), or relative to the folder of the file that sets it (V §9); resolved lexically, canonicalised at qualification; `config show` keeps the written value (D485) | V §9 "relative to the directory of the config file"; `~/` as the global file's other paths | relative to the cwd (changes with where the user runs) |
| D650 | A `sources` path qualifies when it is a checkout (a `.git` entry) whose origin path equals the key (case-insensitive; any host) and D648 holds; else the warning `sources entry <K> (<layer> config): not a checkout of <K>` (class `follow`) or `…: owned by another user` (class `trust`), once per run, only when a want routes to the entry; then the next source | VD48, §6.1, R8.3-1 (the directory never printed); warnings only for entries in use | warning at load for every entry (noise for unused mappings) |
| D651 | Route order (1) `sources` entry → (2) run repositories → (3) group children → (4) API; a used URL entry wins over local copies, a passed-over one falls through to them (S64); a local hit never reaches the API; `LocalCopies` sits beside V1e-1b's slot-pair `Sources`, and `Source::Local { path }` is unchanged (its verdict is `LocalCopies::entry`) | VD39 rev. 3/6; keeps the public `Source` type and its doc test; a repository-slot local path cannot exist (S27, D593) | a `copy` field in `Source::Local` (breaks the public type) |
| D652 | A local read is the address (origin `host_key`, origin path, the want's ref, file): `insert_as(key, scope, read_as = that address)`, so nested wants go to the origin host (VD59 rev. 5, row 74); one followed file per address across routes (D478); `Via::Local` reads a nested same-source want (same host, project, ref) from the same copy | row 74 without the plugin knowing local copies; V §6.1 "fetched the same way" | keeping the written key as `external` (the include's host would be the file host: rev. 4's hole) |
| D653 | A local read takes a slot of the pass's one slot set (≤ 150 for all routes); repositories opened once per canonical directory per run; `locate` and blob reads memoised per run | VD45 "at most 150 external files per pass"; VD43 one read per run | local reads unbounded (a hostile config could make thousands of reads; §L L5) |
| D654 | `<local>` = `no local copy` when no candidate of (1)–(3) was tried, else the first miss in source order (§F.6); `<dir>` = the candidate's `shown` (relative to the cwd, escaped, clipped to `TEXT_MAX`); for a `sources` path `<dir>` is `of sources entry <K> (<layer> config)`; it goes into the row, JSON reason and note (S42); a read's `no local copy; …` tail is rewritten with the want's `<local>` | V §6.1 L2; R8.3-1 forbids the directory of a `sources` path in any note; escape: folder names in a trusted folder are not the user's text | printing the `sources` path (VD74/R8.3-1); the last miss (the first is the user's mapping) |
| D655 | A local read's `verbose` note: `include <label> is read from the local copy <dir> at <refname> (<commit>)`, for a `sources` path `… from sources entry <K> (<layer> config) at …`; full 40-hex commit; once per (label, text) | VD40 ("names directory, ref and commit"); R8.3-1 | an abbreviated SHA (ambiguous) |
| D656 | Text read from a local copy is followed text (VD47): guarded and reported as V1e-1a/1b (by file id); never written; the checkout's working tree, index and refs are never touched | VD47, VD57; V §10 bytes property | — |
| D657 | `deny.toml` allows `Zlib`; DENY and STATIC run in T3 (fail fast) and T37 | R13; V §10 coverage gap | STATIC only at the end (a musl failure after 30 tasks) |
| D658 | D480 is superseded: `LOCAL_LATER` removed; V1e-1b's `route_local_passed_over`, `global_local_path_noted_not_read` and V1e-1c's `local_reason_is_no_local_copy` change (T17, T21) | the carry-over (main spec l.2351) | keeping the note for unqualified paths (the S32 warning replaces it) |
| D659 | Test repositories are built in process by `pin_core::test_support::repo` (`gix`, feature `test-support`), never by a `git` binary | V §10 ("built in temp dirs with `gix`"); the Nix checks have no `git` | committed `.git` folders (git cannot track them) |

### §D Behaviour (README "Behaviour changes (V1e-2a)")

1. Without any switch, a `project:` or `component:` include is read from a local checkout when one qualifies: a
   `[plugins.gitlab-ci.sources]` local path (global or trusted group config), another repository of this run, or a
   checkout directly inside a listed `trusted-groups` folder — in that order. No request is made.
2. A checkout is read at the include's ref from its git objects (`refs/tags/R`, `refs/remotes/origin/R`,
   `refs/heads/R`, a full SHA; no ref: `refs/remotes/origin/HEAD`), never from its working tree; `-v` names the copy,
   the ref and the commit.
3. A checkout qualifies only when its `origin` is the included project (and, for an automatic one, on the include's
   host) and it is yours or root's, or sits directly in a listed trusted folder; a foreign checkout elsewhere is not read
   (a `trust` warning). A `sources` path that fails says so in a warning naming the entry, never the folder.
4. A checkout that lacks the ref, uses reftable, is SHA-256 or lacks an object is passed over; the skip reason names it
   (`local copy <dir> uses reftable; api-includes = false`) instead of `no local copy`.
5. Files a checkout's file includes are asked of the checkout's origin host, not the include's.
6. A `sources` local path in the global config is now read (V1e-1b only noted it); relative paths are relative to the
   config file's folder.

### §E Scenario coverage

| Scenario/row | Check (task) | Planted violation → red | Seen |
|---|---|---|---|
| S21 | `s21_group_follow`, `s21_with_api_includes_still_local` (T22) | API before run repositories | [ ] |
| S31 (H2) | `locate_ref_order` (T5), `read_at_ignores_working_tree` (T8), `s31_local_at_ref` (T26) | read the working tree / `HEAD` | [ ] |
| S32 (H1 b) | `sources_path_wrong_origin` (T14), `route_local_entry_not_checkout_warns` (T17), `s32_wrong_origin_not_read` (T29) | skip the origin check | [ ] |
| S33 (M1) | `group_children_*` (T13), `s33_sibling_from_group_folder` (T35) | siblings only among run repositories | [ ] |
| S41 | `owned_*` (T11), `route_foreign_candidate_warns_next` (T18), `s41_foreign_outside_not_read` (T30) | accept a foreign checkout outside listed folders | [ ] |
| S42 + default (D511) | `unusable_*` (T7), `local_reason_*` (T19), `s42_default_names_copy` (T27) | `no local copy` for an unusable copy; skip the `refStorage` check | [ ] |
| S43 (local) | `s43_local_too_large`, `local_blob_over_cap_no_fallback` (T28) | skip `external_ok` for local reads | [ ] |
| S53, row 74 (r4 M1 b) | `phase_local_file_host_is_origin_host` (T20), `s53_nested_to_origin_host` (T32) | the include's host as the local file's host | [ ] |
| S64 | `route_url_used_wins_over_copies`, `route_url_off_then_copies` (T17), `s64_default_reads_sibling` (T31) | URL used with `api-sources` off | [ ] |
| Bytes unchanged (V §10) | `phase_local_bytes_unchanged` (T20), `local_checkouts_bytes_unchanged` (T23) | followed files `in_run` | [ ] |
| VD43 order, P5 | `local_group_order_independent`, `p5_group_folder_equals_inside_app` (T23) | — (properties; S33's plant covers P5) | [ ] |
| Default no request (VD66, S63) | `local_default_no_request` (T23) | route reads the API with `api-includes` off | [ ] |
| D606/D609 listed folders | `group_children_unlisted_folder_never_scanned` (T13), `only_listed_folders_children` (T36) | scan every chain folder | [ ] |
| D653 slots | `phase_local_takes_slot` (T20) | local read without a slot | [ ] |
| D654 `<local>` | `local_reason_first_miss`, `local_reason_closed_set` (T19) | the last miss | [ ] |
| VD47/VD62 sinks, R8.3-1 | `guard_local_markers_every_sink`, `local_dir_escaped_every_sink`, `sources_path_dir_never_printed` (T33) | locally read files as run files | [ ] |

### §F Snippets

**F.1 `git::read_at`** (`crates/pin-core/src/git/read_at.rs`; types always compiled, functions under `feature = "local"`):
```rust
pub const BLOB_CAP: u64 = 1 << 20;      // = the Files API cap (VD54 `too large`)
pub const TREE_CAP: u64 = 8 << 20;
pub const MAX_COMPONENTS: usize = 64;
pub const SYMREF_DEPTH: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located { pub refname: String, pub commit: String /* 40-hex */, pub blob: String /* 40-hex */, pub size: u64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss { NoCheckout, NoRef, NoFile }          // NotRegular folds into NoFile (D645)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable { Reftable, Sha256, LacksObject { promisor: bool }, Open }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitReadError { NotFound(Miss), Unusable(Unusable), TooLarge, NotUtf8 }

pub struct Repo { /* gix::ThreadSafeRepository, git_dir, promisor */ }
pub fn extensions(config: &str) -> Option<Unusable>;                       // pure (T7)
pub fn open(dir: &Path) -> Result<Repo, GitReadError>;                     // exact dir, isolated (T3)
pub fn locate(r: &Repo, git_ref: Option<&str>, path: &str) -> Result<Located, GitReadError>; // T5–T8
pub fn blob(r: &Repo, l: &Located) -> Result<Arc<str>, GitReadError>;     // ≤ BLOB_CAP, UTF-8 (T8)
pub fn read_at(dir: &Path, git_ref: Option<&str>, path: &str) -> Result<(String, Arc<str>), GitReadError>;
```
`locate` algorithm: `extensions(config of git_dir or commondir)` → `Unusable`; candidate names for `Some(r)`:
`refs/tags/r`, `refs/remotes/origin/r`, `refs/heads/r` (each only if `r` validates), then `r` if `is_commit_sha(r)`;
for `None`: `refs/remotes/origin/HEAD` (follow ≤ `SYMREF_DEPTH`); first that exists → peel to commit (a non-commit →
`NoRef`; missing object → `LacksObject`); walk the path: per component `find_header(tree)` ≤ `TREE_CAP`, decode, find
the entry; last entry mode regular blob else `NoFile`; `find_header(blob)` (missing → `LacksObject`; > `BLOB_CAP` →
`TooLarge`).

**F.2 Vocabulary** (`follow.rs`, T1/T1b):
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LocalKind { Sources, Run, Group }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalCopy {
    pub dir: PathBuf,            // canonical
    pub shown: String,           // relative to the cwd, escaped, clipped; empty for `Sources` (never printed)
    pub host: String,            // origin host, `host_key` form: the file host (D652)
    pub project: ProjectPath,    // origin path
    pub kind: LocalKind,
    pub foreign: bool,           // not owned and not a listed folder's child (D648)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalRefusal { NotCheckout, Foreign }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalCopies { entries: BTreeMap<String, Result<LocalCopy, LocalRefusal>>, auto: Vec<LocalCopy> }
impl LocalCopies {
    pub fn set_entry(&mut self, key: &ProjectPath, v: Result<LocalCopy, LocalRefusal>); // first wins
    pub fn push_auto(&mut self, c: LocalCopy);                                          // Run, then Group
    pub fn entry(&self, project: &str) -> Option<&Result<LocalCopy, LocalRefusal>>;
    pub fn candidates<'a>(&'a self, host: &'a str, project: &'a str) -> impl Iterator<Item = &'a LocalCopy>;
}
pub(crate) trait Locate {
    fn locate(&self, c: &LocalCopy, git_ref: Option<&str>, file: &str) -> Result<Located, GitReadError>;
}
pub(crate) enum Via { Api, Url, Local }
```

**F.3 Route** (T17–T19; V1e-1b's URL arm unchanged):
```rust
pub(crate) struct Routed {
    pub note: Option<String>,
    pub warns: Vec<(WarnClass, String)>,                 // D650 entry warnings, D648 foreign warnings
    pub read: Result<(Admitted, Via), NotRead>,
    pub used: Option<SourceEntry>,
    pub local: Option<(LocalCopy, Located)>,             // Some iff Via::Local
}
pub(crate) fn route(env: &ProjectEnv, loc: &dyn Locate, e: &External, in_followed_file: bool) -> Routed {
    // (1) entry: URL → V1e-1b (used → return; VD44 → return; passed → note, fall through)
    //     Local  → match env.local.entry(project): Some(Ok(c)) → try(c); Some(Err(NotCheckout)) | None → warn
    //              entry_not_checkout(entry), fall through; Some(Err(Foreign)) → warn(trust, entry_foreign(entry))
    // (2), (3): for c in env.local.candidates(host_key(host), project):
    //     c.foreign → warn(trust, foreign_copy(&c.shown)) once; first_miss.get_or_insert(local_miss(c, Foreign))
    //     else try(c)
    // try(c) = match loc.locate(c, git_ref, file) {
    //     Ok(l) => return Routed { read: Ok((Admitted::local(c, e), Via::Local)), local: Some((c, l)), .. },
    //     Err(TooLarge | NotUtf8) => return Routed { read: Err(Unreadable(TOO_LARGE | NOT_UTF8)), .. },
    //     Err(NotFound(m) | Unusable(m)) => first_miss.get_or_insert(local_miss(c, m)) }
    // (4) admit_with(env, e, first_miss.as_deref().unwrap_or(NO_LOCAL_COPY)).map(|a| (a, Via::Api))
}
impl Admitted { pub(crate) fn local(c: &LocalCopy, e: &External) -> Admitted } // host c.host, project c.project, e's ref, file
```

**F.4 Phase** (T20, T21; changes only):
```text
routed(env, ctx as &dyn Locate, f, via, copies, w, e, passed):
  passed → as V1e-1b; w.in_followed_file ∧ via[w.pos.0] == Local ∧ same_source(o.external, e)
         → loc.locate(copies[w.pos.0], e.ref, e.file): Ok → Via::Local read; Err → route(..)   // D652
  else route(env, ctx, e, w.in_followed_file); emit r.note, r.warns (ctx.warn_local_once(class, text))
slot: Ok((a, v)) as today (file_key(&a); one set for Api, Url, Local)                          // D653
batch read: match local { Some((c, l)) => ctx.local_file(&c, &l), None => ctx.gitlab_file(&a).await }
on Ok(t): insert_as(e, scope, a.external(), label, checked) ; via.insert(id, v); if Local: copies.insert(id, c);
          ctx.note_follow_once(label, read_local(..))                                           // D655
relocal(t, local) = t.strip_prefix("no local copy; ").map_or(t, |rest| format!("{local}; {rest}"))  // D654
```

**F.5 Toolkit** (`crates/pin-toolkit/src/local.rs`, T11–T15):
```rust
pub(crate) const GROUP_SCAN_MAX: usize = 2048;
pub(crate) struct Candidate { root: PathBuf, origin: Option<(String, ProjectPath)>, owned: bool, shown: String }
pub(crate) struct RunCandidates(Vec<Candidate>);                       // once per run (T12)
pub(crate) struct GroupScan(RefCell<BTreeMap<PathBuf, Vec<Candidate>>>); // once per folder per run (T13)
pub(crate) fn owned(p: &Process, dir: &Path) -> bool;                  // dir, .git, linked dirs (T11)
pub(crate) fn listed_child(dir: &Path, listed: &[PathBuf]) -> bool;    // parent ∈ listed (T11)
pub(crate) fn run_candidates(p: &Process, roots: &[PathBuf]) -> RunCandidates;
pub(crate) fn entry_verdict(p: &Process, key: &ProjectPath, dir: &Path, listed: &[PathBuf])
    -> Result<LocalCopy, LocalRefusal>;                                 // T14
pub(crate) fn copies(p: &Process, run: &RunCandidates, scan: &GroupScan, group_dirs: &[PathBuf],
                     listed: &[PathBuf], s: &EffSources, home: Option<&Path>) -> LocalCopies; // T15
```

**F.6 Texts** (`follow.rs`, exact):
```rust
pub const NO_LOCAL_COPY: &str = "no local copy";
/// `<local>`: `local copy <dir> has no <ref>` (no ref: `refs/remotes/origin/HEAD`), `… has no file <file> at <ref>`,
/// `… uses reftable`, `… is a SHA-256 repository`, `… lacks an object (partial clone)`, `… lacks an object`,
/// `… is owned by another user`, `… cannot be opened`; `<dir>` = `shown`, or `of sources entry <K> (<layer> config)`.
pub fn local_miss(c: &LocalCopy, entry: Option<&SourceEntry>, why: LocalWhy) -> String;
/// D650: `sources entry <K> (<layer> config): not a checkout of <K>` (follow) / `…: owned by another user` (trust).
pub fn entry_not_checkout(e: &SourceEntry) -> String;
pub fn entry_foreign(e: &SourceEntry) -> String;
/// D648: `local copy <dir> is owned by another user; it is not read` (trust).
pub fn foreign_copy(shown: &str) -> String;
/// D655: `is read from the local copy <dir> at <refname> (<commit>)` / `… from sources entry <K> (<layer> config) at …`.
pub fn read_local(c: &LocalCopy, entry: Option<&SourceEntry>, l: &Located) -> String;
pub fn not_read_off(local: &str) -> String;   // "{local}; api-includes = false"; NOT_READ_OFF == not_read_off(NO_LOCAL_COPY)
// likewise invalid_path, moved, not_allowed(local, h), not_allowed_for(local, h, p)
```
Toolkit: `GROUP_SCAN_MAX` note `group folder <shown> has more than 2048 entries; the rest are not looked at for
checkouts` (verbose).

**F.7 Config** (T2, T10): `Layer.dir: Option<PathBuf>`; `EffSources.bases: BTreeMap<String, PathBuf>`;
`value::local_dir(written: &str, base: &Path, home: Option<&Path>) -> PathBuf`.

### §G Test data

**G.1 Builder and scenes.** `pin_core::test_support::repo::Repo` (T4) builds every repository in process under
`$CARGO_MANIFEST_DIR/.tmp/<test>/`: commits with given files, tags (lightweight, annotated, tag-of-tag), branches,
`refs/remotes/origin/*` and `origin/HEAD`, packed refs, `[remote "origin"] url`, `extensions.*`, a promisor remote, a
removed object, a worktree `.git` file, an alternates file, an uncommitted working file. Scenes (toolkit tests): a
group folder `g/` with `app` (run files) and `lib` (`origin https://gitlab.example.com/teama/ci-lib.git`; `build.yml`
at `origin/HEAD` with `script: echo $TAG` at line 7), `trusted-groups = ["<g>"]` in a global file under a scratch
`$HOME` (`support::home_tree`), `git_ceiling` set (`support::run_group`); the owner seam
(`support::run_group_seamed`) for S41 and T34. Wiremock only for the API variants.

**G.1b Marker rule.** Followed texts in T33 carry `glpat-secret` in values, names and image hosts; `assert_no_marker`
on every run of T22–T23, T26–T36 that reads a followed file.

**G.2 Security checklist.**

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| S1 a local read is git objects at a ref of a qualified checkout; never the working tree or index (VD57) | T8, T26 | read the working tree | [ ] |
| S2 no repository config names a local path (S27 unchanged); a repository slot never holds a local copy | existing S27 tests, T15 | — (construction) | [ ] |
| S3 ownership: directory, `.git`, linked git dirs through the D182 seam; foreign read only as a listed folder's child | T11, T18, T30 | check only `.git`; accept foreign outside | [ ] |
| S4 symlinks: group children never followed; a `.git` link judged by its own owner; tree links refused; a `sources` path canonicalised | T8, T11, T13, T34 | `metadata` in the scan | [ ] |
| S5 siblings only in listed folders (D606, D609), none in CI by default | T13, T36 | scan every chain folder | [ ] |
| S6 origin check: path = project (and host = include host for (2), (3)) | T1b, T14, T18, T29 | skip the origin or host check | [ ] |
| S7 file host of a local read = origin host (row 74) | T20, T32 | the include's host | [ ] |
| S8 hostile repository: isolated open, nothing executed, includes not followed, ref names validated, symref depth, size caps, alternates bounded | T3, T5, T6, T8, T9 | `gix::open` defaults | [ ] |
| S9 bounds: ≤ 150 reads per pass over all routes; ≤ 2 048 children per folder; one open per directory | T13, T16, T20 | local read without a slot | [ ] |
| S10 a `sources` path's directory in no output; `<dir>` escaped and clipped | T19, T33 | print the path | [ ] |
| S11 locally read text guarded in every sink | T33 | locally read files as run files | [ ] |
| S12 nothing written to a checkout | T20, T23 | followed files `in_run` | [ ] |
| S13 a default run makes no request | T23 | API with the switch off | [ ] |
| S14 a used URL entry wins over local copies; an unused one falls through (S64) | T17, T31 | URL with `api-sources` off | [ ] |

**G.3 Lane controls.** Each A lane first runs its file against the Join B prerequisite commit (green), then plants per
task, sees red, reverts, commits with `planted: … red seen`. A lane never edits production code; a test that needs one
stops the lane (a fix task `T24x`/`T25x` is opened by the orchestrator).

### §H Type checking and testing strategy

- **Type checker** (clippy `-D warnings`): T1's `ProjectEnv.local` meets struct literals without `..` (T0 counts them;
  `project_env.rs` `build` is T2's); T2's `EffSources.bases` likewise; `Via::Local` makes every `match via` decide
  (exhaustive, no `_`); `Locate` and `route` stay crate-private (doc tests); `LocalKind`'s exhaustive matches in the
  texts force `Sources` to name the entry, never `shown`.
- **Units**: pin-core `git/read_at.rs` (builder repositories; no `git` binary), `follow.rs` (route, texts, `<local>`;
  a fake `Locate`), `run/remote.rs` (memo), `run/pass/follow.rs` (builder repositories plus wiremock); toolkit `local.rs`
  (seam, scratch folders), `config/*` (base folders), `project_env.rs`.
- **Binary**: `tests/local_{sources,refs,trust,host,group}.rs` through `support::run_group`/`run_group_seamed`/
  `run_stub_with`; snapshots only with prefix `local_` (SNAP0); `follow_base` untouched (GOLD0).
- **Properties**: T1b (candidate order), T5 (ref order), T8 (working tree ignored), T12 (order independence), T18 (local
  hit never API), T19 (`<local>` closed set), T23 (no request by default; bytes unchanged; VD43; P5); expectations derive
  from the builder's commits and the request logs; literals only for user texts (§F.6).
- **Nix**: NIX at T3 and the joins (the `deny` check); STATIC at T3 and T37.
- **Live**: none new.

### §J Coverage gap (human runs)

- Real reftable (`git init --ref-format=reftable`) and partial-clone (`--filter=blob:none`) repositories made by `git`,
  once per `gix` upgrade (V §10).
- A real foreign-owned checkout (a second user, or a root-owned one under `sudo`) outside and inside a listed folder.
- The static binary (`result/bin/pin-toolkit`) run once against a real sibling checkout on a musl-only host.
- A real group folder with many (> 2 048) entries: the note and the wall time.

### §K Risks

- R1 `gix` static/musl build fails — T3 runs STATIC first; stop and escalate (§L L1); D642 keeps the swap to one file.
- R2 `gix` API names differ from §F.1's sketch — §F.1 fixes behaviour, not calls; T3 records the version and the
  implementor maps the calls; the backend-neutral types keep the phase independent.
- R3 existing tests change because a run repository or group child now serves an include — T0's inventory; SNAP0's list.
- R4 TOCTOU between `owned` and `open` (a checkout swapped after the check) — the same residual class as M-G's N3 (a);
  needs write access to a listed folder; recorded for the security review.
- R5 run repositories are as trusted as the run: an unpacked archive inside the run folder with a `.git` naming
  `teama/ci-lib` serves that project's includes — its text is followed text (guarded); documented (README Security).
- R6 V1e-1c rebase: 1c's `local_reason_is_no_local_copy` and texts in `follow.rs` — §N; T0 re-inventories.
- R7 wall time of group scans in large folders — capped (D647), scanned once per run; §J.
- R8 disk: two targets at a time; STATIC in `/nix/store`.

### §L Open for main (recommended defaults)

- L1 (`gix` vs shell-out) The owner already chose `gix` (Q2, notes l.38, VD40; R13 accepted: +121 crates, +860 KB, `Zlib`
  licence, reftable silent miss handled by D643, SHA-256 not supported (unusable, next source), musl untested). Shell-out:
  0 crates, +56 KB, but a `git` binary everywhere (breaks the static-binary promise), lazy fetch unless
  `GIT_NO_LAZY_FETCH=1` (git ≥ 2.44), env hygiene. **Recommended: no owner question; build with `gix`; T3 fails fast on
  DENY/STATIC and stops for the owner only then.**
- L2 (outline §7 Q2) The N1 widening is V1e-2b's (owner decision), not 2a's. **Recommended: as the outline.**
- L3 (D648) Ownership = D182's predicate (current user **or root**) on the directory, `.git` and linked git dirs; the
  foreign exception only for **direct children of a listed** `trusted-groups` folder. VD49 says uid = euid and "inside a
  trusted-groups folder". **Recommended: D648** (root-owned container checkouts; D606/D609's trust boundary).
- L4 (D654, D655) For a `sources` path, `<dir>` and the read note name the entry (`local copy of sources entry
  teama/ci-lib (global config) has no v1`), never the directory (R8.3-1 over L2's `<dir>`). **Recommended.**
- L5 (D653) Local reads share the 150-read slot set with API reads (VD45 "external files"). **Recommended.**
- L6 (D649) `sources` local paths: absolute, `~/`, or relative to the setting file's folder. **Recommended.**
- L7 (D643, D645) Texts not in V §6.1 L2: `has no file <file> at <ref>`, `cannot be opened`, `lacks an object` without
  `(partial clone)` when no promisor is configured. **Recommended.**
- L8 Overflow block D660–D669 for review fixes. **Recommended: confirm.**

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| Lane 0 | T0–T3 (incl. T1b) | sonnet high (T3: opus high — STATIC/DENY gate) |
| G1, G2 | T4–T6, T7–T9 | opus high |
| O1, O2 | T10–T12, T13–T15 | sonnet high |
| F1, F2 | T16–T18, T19–T21 | opus high |
| serial | T22–T23 | sonnet high |
| reviews | T24 (review card), T25 (Opus) | — |
| A1, A2 | T26–T28, T29–T31 | sonnet high |
| A3, A4 | T32–T34, T35–T36 | sonnet high (A3: guard, high) |
| close | T37–T39 | sonnet high; T40 Opus |

### §N Interaction with V1e-1c and V1e-2b

**V1e-1c** (merges first; BA is after it). Files both touch: pin-core `follow.rs` (1c's T30 plant at `not_allowed`
l.412; 2a's T19 changes its signature, keeping the `no local copy` form), `plugin.rs` (`ProjectEnv.unseen_include`,
D610, beside 2a's `local`), `run/pass/follow.rs` (1c's tab-retry charge D498 is in `yaml.rs`; low conflict); toolkit
tests: 1c's `tests/anyway_residuals.rs` `local_reason_is_no_local_copy` asserts the `LOCAL_LATER` note for `sources`
local entries — 2a's T21 owns its permitted change (the clause becomes the D650 warning; the `no local copy` clause stays
true for corpora without local copies). T0 re-runs §A.3 at BA and corrects line numbers.

**V1e-2b** (after 2a): reads `Located.refname` for branch-like detection (`refs/tags/…` or a SHA ⇒ not branch-like) and
`LocalCopy.host` as the check's file host; adds `check-upstream` beside `api-sources` in the settings files 2a does not
touch. No 2a file is reserved for it.

### §O Decisions taken alone (planner; main may overrule by number)

- Design: D640 (discovery in the toolkit), D641 (`locate`/`blob` split), D642 (feature `local`, isolated open), D643
  (own `extensions` parse), D644 (ref validation, symref depth), D645 (manual tree walk, caps), D647 (scan rules, 2 048
  cap, order), D650 (warn only when used), D651 (`LocalCopies` beside `Sources`), D652 (origin address as `read_as`,
  `Via::Local`), D656, D657 (STATIC in T3), D658, D659.
- Asked in §L although decided: D648 (L3), D654/D655 (L4), D653 (L5), D649 (L6), texts (L7), overflow (L8).
- Process: two targets at a time; lanes G ∥ O, then F serial (F's tests use real builder repositories, so F follows
  G); four test lanes in two waves; one new test file per lane; `tests/support/mod.rs` untouched.

### §P Plan review resolution

Pending: plan review by a fresh read-only subagent (Opus). Findings and their resolution go here (rev. 2).
