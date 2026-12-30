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
- Branch `v1e2a`, worktree `/home/pallon/projects/pin-toolkit/.worktrees/v1e2a`, from `main` after V1e-1c's merge.
  **BA = `d204f365`** (main, T0; never `merge-base`, D343). Planned against `4728b9ed`; T0 corrected §A.2.
- Review dir `$RD = /home/pallon/projects/pin-toolkit/.superpowers/sdd/2026-12-23-v1e2a/` (not committed).
- Plan review: done (`review-v1e2a-plan`, `.superpowers/sdd/2026-12-10-v1e2/plan-review.md`, approve-with-fixes);
  every finding applied in rev. 2 (§P, D660–D666).

Invariants (as V1e-1c §Invariants, with these values):
- GATE: `cd <wt> && source /home/pallon/projects/pin-toolkit/.tmp/env.sh && export CARGO_TARGET_DIR=/home/pallon/projects/pin-toolkit/.worktrees/.target-<name> && bash scripts/gate.sh`,
  `<name>` = `v1e2a` (serial) or `v1e2a-<lane>`. `env.sh` sets the toolchain (rustc 1.99.1, the flake's; the planned
  1.95.0 store path is gone), `CARGO_INCREMENTAL=0`, `CARGO_HOME` and `XDG_CACHE_HOME`; every cargo and nix command below
  runs after it. NIX: `bash scripts/nix-check.sh --fallback`
  (includes the `deny` flake check, `nix/checks.nix:394`). STATIC: `nix build .#pin-toolkit-static --no-link`
  (`flake.nix:22`). DENY: `nix develop -c cargo deny check bans licenses sources` (devShell has `cargo-deny`,
  `flake.nix:42`; offline: `advisories` needs the network and is left to CI, review L6).
- **Disk** (81 GB free at planning; a target is 20–40 GB): at most **two** targets at once. The serial target is deleted
  before each Fork and rebuilt after the Join; before a Fork `df --output=avail -BG /home/pallon/projects/pin-toolkit | tail -1`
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
  in the task that makes them (T17 only, D661). Build-up allowance as D337: `// build-up: V1e2a.Tn`; T37 checks none is left.
- Tests write only under `$CARGO_MANIFEST_DIR/.tmp/`; git repositories for tests are built in process with the fixture
  builder (T4, `gix`, no `git` binary); never `/tmp`. Network: wiremock only.
- Layering: pin-core stays generic (`follow.rs` vocabulary only: "local copy", "checkout"); `gix` only in
  `crates/pin-core/src/git/read_at.rs` (R13, D642); discovery, ownership (D182 seam) and path resolution in the toolkit.
- Size ≤ 50 production lines per task (else split with a letter suffix). Hostile-input bounds as release `if`s, never
  `debug_assert` (D506). Every review-fix task gets a spot check by a fresh read-only subagent.
- Lanes ≤ 6 tasks; each lane owns its files (§B.3) and ends with TC ''/TT '' for its crates.

## V1e-2a: local sources, offline (≈ 1 000 production lines, ≈ 2 900 test lines; 48 tasks, 25 with production code) (branch: v1e2a; depends: V1e-1c merged, BA)

Acceptance:
- S21, S31, S32, S33, S41, S42 (with its default variant, D511), S43 (local-copy variant), S53 (default and
  `--api-includes`), S64, row 74; V §10 properties (bytes unchanged incl. working tree, VD43 order, P5); a component
  include tries every template path locally before the API (D660); every §E and §G.2 plant seen red.
- A default run makes no network request (S63 holds over every new fixture); local reads need no switch (VD66: they are
  not remote reads).
- DENY and STATIC green at T3 and T37; release binary size delta recorded at T37 only (R13: ≈ +860 KB expected; at
  T3 nothing calls `gix`, so LTO strips it and the delta means nothing, review L6).
- OPT0 at every commit; GATE, NIX, DRIFT green at the joins and T37; no build-up marker left.

### Lane 0 — base and scaffold (serial; worktree `v1e2a`; target `.target-v1e2a`)

- [x] V1e2a.T0: Base and inventory. Record BA (main after V1e-1c's merge); GATE and NIX at BA into `$RD/base.md`; run every
  §A.3 grep and correct §A.2 in place, ending with a line starting `A.2 verified at BA (`; list every existing test or
  fixture where a run repository or a child of a listed group folder has an origin some include of the run names
  (`support::origin(` calls, group fixtures): expected none; each found one joins SNAP0's list with its expected change;
  count `EffSources {` and `ProjectEnv {` literals without `..` (each joins T1/T2's `files:`); run
  `grep -rn 'LOCAL_LATER\|not read in this version' crates` and confirm its hits are exactly T17's permitted changes
  (D661; another hit joins T17's list before T17 starts); record the current `gix` release, its MSRV (≤ the toolchain's 1.99.1), whether
  it has the config keys `core.useReplaceRefs` and `gitoxide.objects.allocLimit` (D664), free disk, and the release
  binary size at BA (`cargo build --release -p pin-toolkit`, stripped; T37's baseline). No production code.
  files: docs/plans/v1e2a-local-sources.md · verify: GATE · check: `grep -q '^A.2 verified at BA (' docs/plans/v1e2a-local-sources.md` · depends: —
- [x] V1e2a.T1: pin-core vocabulary and stubs (D640, D641, D651; §F.1, §F.2). `git.rs`: `mod read_at;` with the
  backend-neutral types `Located`, `GitReadError`, `Miss`, `Unusable` and the caps (always compiled, no `gix`);
  `follow.rs`: `LocalKind`, `LocalCopy`, `LocalRefusal`, `LocalCopies` (`set_entry`, `push_auto`, `entry`,
  `candidates` as typed wrong stubs: no-op, `None`, empty), `Via::Local`, the crate-private trait `Locate`;
  `plugin.rs`: `ProjectEnv.local: LocalCopies` (Default empty); `admit_as` gains the arm `Via::Local => admit(env, e)`
  (build-up, T21 replaces it); toolkit `project_env.rs` `build` (the `ProjectEnv` literal without `..`, as V1e-1b H1):
  `local: LocalCopies::default()`. Doc tests `local_copies_are_public`, `locate_is_crate_private`
  (`compile_fail,E0603`). Behaviour unchanged. Size ≈ 50.
  files: crates/pin-core/src/{git.rs,git/read_at.rs,follow.rs,plugin.rs}, crates/pin-toolkit/src/project_env.rs · verify: TC follow && TC git && TT project_env && OPT0 · check: `grep -q 'pub struct LocalCopies' crates/pin-core/src/follow.rs` · depends: T0
- [x] V1e2a.T1b: `LocalCopies` for real (D647, D651; §F.2): `set_entry` (key parsed, ASCII-lowercased; first wins),
  `push_auto` (caller order kept), `entry`, `candidates(host, project)` (`host_key` equal, project case-insensitive,
  source order: `Run` before `Group`, then push order). RED (`follow.rs` tests): `local_entry_case_insensitive`,
  `local_candidates_host_must_match`, `local_candidates_run_before_group`, property `local_candidates_order_kept`
  (∀ shuffled pushes within a kind: candidates = the kind-stable sort). Stub: T1's. Planted: `candidates` ignores the
  host → `local_candidates_host_must_match` red. Size ≈ 30.
  files: crates/pin-core/src/follow.rs · verify: TC local_ && OPT0 · check: `grep -q 'fn local_candidates_run_before_group' crates/pin-core/src/follow.rs` · depends: T1
- [x] V1e2a.T1c: One git-dir resolver and the git-file guard (D665, D663; review L4, M3; §F.1b). `git.rs`:
  `GitDirs { git_dir, common }`, `NoGitDirs { Missing, Refused(Refused), CommonDirInGitDir }` (a new type: `Refused`
  l.85 is matched exhaustively at `pin-toolkit/src/ignore_files.rs:290` and `policy/own_path.rs:378`, so it gains no
  variant), `pub fn git_dirs(root, trusted) -> Result<GitDirs, NoGitDirs>`: a `.git` directory → `git_dir = root/.git`
  (accepted by `trusted`; a `commondir` entry inside it → `CommonDirInGitDir`, git follows it, we refuse); a `.git` file
  → `linked_git_dirs` (l.168, unchanged); none → `Missing`. `pub(crate) fn git_file_ok(path) -> Result<(), Refused>`:
  `symlink_metadata` absent → `Ok`; a regular file ≤ `GIT_FILE_CAP` → `Ok`; a FIFO, device, symlink or larger file →
  `Err`. `owned` (T11), `read_at::open` (T3) and `extensions` (T7) all take their git dirs from `git_dirs`. RED (`git.rs`
  tests, scratch folders as l.291 ff.): `git_dirs_dot_git_dir`, `git_dirs_worktree_file`, `git_dirs_missing`,
  `git_dirs_untrusted`, `hostile_commondir_in_git_dir`, `git_file_ok_forms` (absent, regular, oversize, symlink, FIFO via
  `mkfifo` as l.605). Stub: `Err(Missing)`. Planted: ignore `commondir` in a `.git` directory →
  `hostile_commondir_in_git_dir` red. Size ≈ 35.
  files: crates/pin-core/src/git.rs · verify: TC git_dirs && TC git_file_ok && TC hostile_commondir && OPT0 · check: `grep -q 'fn hostile_commondir_in_git_dir' crates/pin-core/src/git.rs` · depends: T1b
- [x] V1e2a.T2: Toolkit scaffold (D647, D649; §F.5, §F.7). `config/mod.rs`: `Layer.dir: Option<PathBuf>` (the
  folder of the file a global or group layer came from, as opened: its lexical parent, **not** canonicalised, D649
  rev. 2), `EffSources.bases: BTreeMap<String, PathBuf>`
  (folded key → folder of the file whose trusted entry won; filled by the fold); `config/value.rs`: `pub fn
  local_dir(written, base, home) -> PathBuf` typed wrong stub (returns `base`); new `src/local.rs` with `RunCandidates`,
  `GroupScan`, `copies(..) -> LocalCopies` stubs (empty); `project_env::build` takes `local: LocalCopies` (lib.rs:504
  passes `LocalCopies::default()`). Size ≈ 45.
  files: crates/pin-toolkit/src/{config/mod.rs,config/value.rs,local.rs,lib.rs,project_env.rs} · verify: TT config && TT project_env && OPT0 · check: `grep -q 'pub fn local_dir' crates/pin-toolkit/src/config/value.rs` · depends: T1c
- [x] V1e2a.T3: The `gix` dependency and its acceptance (D642, D657; R13; §L L1). Workspace `gix = { version = "<T0's>",
  default-features = false, features = ["sha1"] }`; pin-core `gix = { workspace = true, optional = true }`, feature
  `local = ["dep:gix"]`, enabled by pin-toolkit's normal and dev dependency; `deny.toml` `allow` gains `"Zlib"`
  (l.12). `git/read_at.rs`: `open` for real behind `#[cfg(feature = "local")]`: `git::git_dirs(dir, |_| true)` (T1c;
  ownership is the toolkit's, D648): `Missing` → `NotFound(NoCheckout)`, `Refused(_)` | `CommonDirInGitDir` →
  `Unusable(Open)`; `gix` opens exactly `git_dir` (never the worktree as a git dir, review L4; `open_path_as_is(true)`,
  no upward search) with `Options::isolated()` and `config_overrides(["core.useReplaceRefs=false",
  "gitoxide.objects.allocLimit=<TREE_CAP>"])` (D664; each only if T0 found the key, else recorded in §K); `git_dir`
  and `promisor` recorded; test-only `Repo::config_files() -> Vec<PathBuf>` (`#[cfg(any(test, feature =
  "test-support"))]`, the paths of `config_snapshot()`'s section metadata). RED (repositories made with `gix::init`
  inside the test; T4's builder comes later): `open_exact_dir_only` (a subfolder of a checkout →
  `NotFound(NoCheckout)`), `open_no_git_entry`, `open_isolated_config_files_only` (the repository's `config` has
  `include.path` and `includeIf "gitdir:…".path` naming files under `.tmp`: `config_files()` = `[<git_dir>/config]`, the
  API overrides having no path;
  replaces rev. 1's `$HOME` canary, which cannot reach `gix`: no env-map API, and the process env is off limits,
  review M4), `open_permissions_isolated` (the opened repository's permissions equal `Options::isolated()`'s; field
  by field if `Permissions` has no `PartialEq`). Planted: `Options::default()` → both red. Fails fast: DENY and STATIC
  run here (STATIC proves the musl build of every `gix` crate compiles, not that it runs: §J, T37); if STATIC fails,
  stop and report (§L L1). The only task that changes Cargo files; the commit body records the crates added and the
  `gix` version (no size delta: nothing calls `gix` before T16, review L6). Size ≈ 50.
  files: Cargo.toml, Cargo.lock, crates/pin-core/Cargo.toml, crates/pin-toolkit/Cargo.toml, deny.toml, crates/pin-core/src/git/read_at.rs · verify: TC open_ && DENY && NIX && STATIC · check: `grep -q 'fn open_isolated_config_files_only' crates/pin-core/src/git/read_at.rs` · depends: T1c, T2

**Fork A** (orchestrator; disk rule): delete the serial target; open lanes G and O from the T3 commit.

### Lane G — reading git objects (`.worktrees/v1e2a-g`; ∥ O; T4–T9; legs G1 T4–T6, G2 T7, T7b, T8, T8b, T9)

- [x] V1e2a.T4: Fixture builder (D659; §G.1). `pin_core::test_support::repo` (feature `test-support` + `local`):
  `Repo::init(dir)`, `blob`, `tree`, `commit`, `tag` (lightweight, annotated, tag-of-tag), `branch`, `remote_ref`,
  `origin_head(symref)`, `pack_refs`, `config(section.key, value)`, `remove_object`, `worktree(dir)` (a `.git` file with
  `gitdir:` and `commondir`), `origin(url)`, `working_file` (an uncommitted file), `replace(from, to)`
  (a `refs/replace/<from>` ref, D664), `raw_object(kind, bytes)` (an object of any size, for header caps). Test-only code; its own tests
  `builder_round_trip` (a built commit's tree is read back with `gix`). No production code.
  files: crates/pin-core/src/test_support.rs, crates/pin-core/src/test_support/repo.rs · verify: TC builder_ && OPT0 · check: `grep -q 'fn builder_round_trip' crates/pin-core/src/test_support/repo.rs` · depends: T3
- [x] V1e2a.T5: `locate` ref order and ref names (D644; VD50). `refs/tags/R` → `refs/remotes/origin/R` → `refs/heads/R`
  → R as 40-hex; R validated as a ref name component (no `..`, no leading `-` or `/`, no control byte, ≤ 255 bytes; else
  `NotFound(NoRef)`); no revspecs. RED (`read_at.rs` tests): `locate_tag_before_branch`, `locate_remote_before_head`,
  `locate_sha_last`, `locate_revspec_refused` (`main~1`, `HEAD`, short SHA), `locate_ref_traversal_refused`
  (`../../config`, `-x`, `a\nb`), property `locate_ref_order` (∀ subsets of {tag, remote, head, sha} present: the first
  in VD50's order wins; `Located.refname` names it), `hostile_fifo_ref_no_hang` (`refs/tags/v1` a FIFO, `mkfifo` as
  `git.rs:605`: `locate` returns `Unusable(Open)`; run on a thread, red after 10 s). Each candidate loose ref under the
  git dir and the common dir passes `git::git_file_ok` before `gix` reads it (D663; else `Unusable(Open)`). Stub:
  `NotFound(NoRef)`. Planted: heads before remotes → `locate_ref_order` red; drop the loose-ref guard →
  `hostile_fifo_ref_no_hang` red (hang). Size ≈ 50.
  files: crates/pin-core/src/git/read_at.rs · verify: TC locate_ && TC hostile_fifo_ref && OPT0 · check: `grep -q 'fn locate_ref_order' crates/pin-core/src/git/read_at.rs` · depends: T4
- [x] V1e2a.T6: Default ref, peeling, layouts (D644). No ref → `refs/remotes/origin/HEAD` (symbolic, followed ≤
  `SYMREF_DEPTH` = 5, else `NotFound(NoRef)`); annotated tags and tag-of-tag peeled to a commit (a tag of a tree or
  blob → `NotFound(NoRef)`); peeling ≤ `PEEL_DEPTH` = 5 tag objects (deeper → `NotFound(NoRef)`); each tag and commit
  object's header size ≤ `HEADER_CAP` (1 MiB) before it is decoded, else `Unusable(Open)` (D663; review M3); packed
  refs; a worktree `.git` file (its `commondir`). RED: `locate_origin_head`, `locate_symref_loop_no_ref`,
  `locate_annotated_tag_peeled`, `locate_tag_of_blob_no_ref`, `locate_tag_chain_depth`, `locate_packed_refs`,
  `locate_worktree_commondir`, `hostile_huge_commit_header` (a 2 MiB commit object via `raw_object` →
  `Unusable(Open)`, nothing decoded). Planted: no header cap → `hostile_huge_commit_header` red. Size ≈ 47.
  files: crates/pin-core/src/git/read_at.rs · verify: TC locate_ && TC hostile_huge_commit && OPT0 · check: `grep -q 'fn locate_symref_loop_no_ref' crates/pin-core/src/git/read_at.rs` · depends: T5
- [x] V1e2a.T7: Unusable repositories (D643, D663; VD50, S42). Before `gix` opens anything: the fixed git files of
  `git_dirs`' git dir and common dir (`HEAD`, `config`, `packed-refs`, `objects/info/alternates`) pass
  `git::git_file_ok` (else `Unusable(Open)`; the `.git` file and `commondir` are read capped by `git_dirs` already);
  then the `config` (for a worktree the common dir's) is read capped (`read_capped`, `git.rs:208`) and parsed by
  `extensions(text)` (pure):
  `extensions.refStorage` other than `files` → `Reftable`; `extensions.objectFormat = sha256` → `Sha256`; a missing
  object (commit, tree or blob header) → `LacksObject { promisor }` (`promisor`: `extensions.partialClone` or any
  `remote.*.promisor = true`); any other open error → `Unusable(Open)`. RED: `extensions_detected` (table: key case,
  quotes, sections, comments), `unusable_reftable`, `unusable_sha256`, `unusable_missing_blob_partial`,
  `unusable_missing_commit_not_partial`, `unusable_worktree_common_config`, `hostile_dev_zero_packed_refs`
  (`packed-refs` a symlink to `/dev/zero` → `Unusable(Open)`, no read), `hostile_fifo_head`. Planted: skip the
  `refStorage` check → `unusable_reftable` red (`gix` reports `NotFound`, the silent miss of the evaluation); drop the
  fixed-file guard → `hostile_dev_zero_packed_refs` red (memory or hang; run on a thread, red after 10 s). Size ≈ 50.
  files: crates/pin-core/src/git/read_at.rs, crates/pin-core/src/git.rs (`read_capped` → `pub(crate)`) · verify: TC unusable_ && TC extensions_ && TC hostile_ && OPT0 · check: `grep -q 'fn unusable_reftable' crates/pin-core/src/git/read_at.rs` · depends: T6
- [x] V1e2a.T7b: Files T7's list misses, one reading of `commondir` (D667; lead, from the findings of T3 and G1).
  (1) `config.worktree` and the linked git dir's `gitdir` pass `git_file_ok`. (2) The alternates chain is walked before
  `gix` opens anything, with `gix`'s own parser (`gix::odb::alternate::parse`): each `info/alternates` passes
  `git_file_ok`; more than `ALTERNATES_DEPTH` = 5 in a chain (so a loop) or `ALTERNATES_MAX` = 32 in all →
  `Unusable(Open)`. (3) `linked_git_dirs` trims `commondir` at its end only, as git does; after the open, the common dir
  `gix` opened must be the one `git_dirs` resolved (both canonicalised), else `Unusable(Open)`. RED:
  `hostile_fifo_config_worktree`, `hostile_fifo_worktree_gitdir`, `alternates_single` (works before and after),
  `hostile_fifo_alternates_chain`, `hostile_alternates_excess`, `open_commondir_no_divergence` (a leading blank; not
  UTF-8), `commondir_trimmed_at_its_end` (`git.rs`). Planted: check the checkout's own alternates file only →
  `hostile_fifo_alternates_chain` red (hang); trim both ends, or no common dir check → `open_commondir_no_divergence`
  red. Size ≤ 50.
  files: crates/pin-core/src/git/read_at.rs, crates/pin-core/src/git.rs · verify: TC hostile_ && TC alternates_ && TC commondir && TC open_ && OPT0 · check: `grep -q 'fn open_commondir_no_divergence' crates/pin-core/src/git/read_at.rs` · depends: T7
- [x] V1e2a.T8: Tree walk, entries, caps (D645; VD57). `locate` walks the path itself: one leading `/` dropped,
  components non-empty, not `.` or `..`, ≤ `MAX_COMPONENTS` = 64; each tree's header size ≤ `TREE_CAP` (8 MiB) before it
  is decoded; the last entry must be a regular blob (`Blob`, `BlobExecutable`): a link, a submodule or a tree →
  `NotFound(NotRegular)`; a missing name → `NotFound(NoFile)`; the blob's header size > `BLOB_CAP` (1 MiB) → `TooLarge`.
  RED: `locate_path_components`, `locate_symlink_entry_refused`, `locate_submodule_entry_refused`,
  `locate_tree_entry_refused`, `locate_blob_cap_by_header`, `locate_broken_tree_is_unusable`, `locate_tree_cap`; the
  file's own blob and tree in `unusable_missing_blob_partial`. Size ≈ 50.
  files: crates/pin-core/src/git/read_at.rs · verify: TC locate_ && TC unusable_ && OPT0 · check: `grep -q 'fn locate_symlink_entry_refused' crates/pin-core/src/git/read_at.rs` · depends: T7b
- [x] V1e2a.T8b: The blob's text (split from T8 for size; D641, D645; VD57). `blob` checks the blob's header again
  (≤ `BLOB_CAP`), decodes it, UTF-8 or `NotUtf8`. `read_at` = `open` + `locate` + `blob`; its id is the commit. RED:
  `blob_not_utf8`, `blob_checks_again`, property `read_at_ignores_working_tree` (∀ edits to the working file and the
  index: the text equals the committed blob). Planted: read the working file when the tree lookup fails →
  `read_at_ignores_working_tree` red. Size ≈ 20.
  files: crates/pin-core/src/git/read_at.rs · verify: TC read_at_ && TC blob_ && OPT0 · check: `grep -q 'fn read_at_ignores_working_tree' crates/pin-core/src/git/read_at.rs` · depends: T8
- [x] V1e2a.T9: Hostile repositories (D642, D653; §G.2 S8). RED: `hostile_config_runs_nothing` (`core.fsmonitor`,
  `core.hooksPath` + hooks, `filter.*.process`, `diff.*.textconv`, `core.sshCommand`, `uploadpack.packObjectsHook`
  each pointing at a script that writes a canary under `.tmp`: no canary after `read_at`), `hostile_include_not_followed`
  (`include.path` to a file that sets `extensions.refStorage = reftable`: still usable, and `config_files()` holds only
  `<git_dir>/config`), `replace_refs_ignored` (D664: `replace(c1, c2)`, c2's tree differs: `locate` at `v1` → c1 names
  c1 and its blob is c1's), `hostile_alternates_bounded`
  (an `objects/info/alternates` loop and an entry outside the repository: `read_at` returns within the test's time bound,
  reads only objects), `hostile_huge_packed_refs` (100 000 refs: `locate` within the bound), `hostile_deep_trees`
  (65 components → `NotFound(NoFile)` before any decode past 64). Test-only unless a red needs a guard (then ≤ 20 lines in
  `read_at.rs`, named in the commit). Planted (rev. 2, review M4: rev. 1's "`gix` defaults →
  `hostile_include_not_followed`" cannot go red, `gix` ignores `refStorage`): drop `core.useReplaceRefs=false` →
  `replace_refs_ignored` red; `Options::default()` → `hostile_include_not_followed` red by its `config_files()` clause.
  files: crates/pin-core/src/git/read_at.rs · verify: TC hostile_ && TC replace_refs && TC open_ && OPT0 · check: `grep -q 'fn replace_refs_ignored' crates/pin-core/src/git/read_at.rs` · depends: T8b

Lane G ends with TC ''.

### Lane O — discovery and ownership in the toolkit (`.worktrees/v1e2a-o`; ∥ G; T10–T15; legs O1 T10–T12, O2 T13–T15)

- [x] V1e2a.T10: `sources` local path base (D649 rev. 2; V §9 l.2116; review M5). `local_dir`: absolute as written;
  `~/…` against the canonical `$HOME` (`group::canonical_home`, as `trusted-groups`); else joined to `base` and
  normalised lexically (`.` dropped, `..` pops one component, as `cd -L`; no I/O). `base` = the lexical parent of the
  path the loader opened (the global file: `config::global_path` l.896, `--global-config`, `PIN_TOOLKIT_GLOBAL_CONFIG`,
  made absolute against the cwd, `~` expanded; a group file: its folder, group files are never links, D542), **never
  canonicalised**: a Home-Manager-linked `config.toml` (D255) canonicalises into `/nix/store`, where `../ci-lib` is no
  checkout. Only T14 canonicalises the joined result. The global and group loaders set `Layer.dir`; the fold fills
  `EffSources.bases` from the layer whose trusted entry wins. RED: `local_dir_forms` (`/srv/x`, `~/x`, `../x`, `x/./y`,
  `a/../../x`), `sources_base_global_file_dir`, `sources_base_nearest_group_wins`, `sources_base_symlinked_global_file`
  (the global `config.toml` a symlink into a `store/` folder under `.tmp`, and a variant whose config folder is the
  link: `"../ci-lib"` resolves beside the link, never under `store/`). Stub: T2's. Planted: canonicalise `base` →
  `sources_base_symlinked_global_file` red. Size ≈ 40.
  files: crates/pin-toolkit/src/config/{value.rs,mod.rs} · verify: TT local_dir && TT sources_base && OPT0 · check: `grep -q 'fn sources_base_nearest_group_wins' crates/pin-toolkit/src/config/mod.rs` · depends: T2
- [x] V1e2a.T11: Ownership (D648; VD49, D182). `local::owned(p, dir)`: the directory entry, its `.git` entry and, behind
  a `.git` file, the gitdir and common dir (`git::git_dirs(dir, |d| config::git_trusted(p, d))`, T1c; any `NoGitDirs`
  but `Missing` → not owned) all pass `config::git_trusted` (current user or root, D182 kept, main 2026-12-10;
  `symlink_metadata`, links not followed; the `Process::owner_check` seam);
  `local::listed_child(dir, listed)`: `dir`'s parent is one of the run's canonical `trusted-groups` entries
  (`RunConfig.trusted_groups`, `config/mod.rs:1568`). RED (`local.rs` tests, seam): `owned_all_entries`,
  `owned_dir_foreign`, `owned_git_foreign`, `owned_linked_gitdir_foreign`, `owned_symlinked_git_is_link_owner`,
  `owned_root_accepted` (the seam returns `Owner::Root`, `config/mod.rs:1676`, for the directory and `.git`: owned;
  pins D648's deviation from VD49's uid = euid, review M6), `listed_child_direct_only` (a grandchild and a child of an unlisted folder below a listed one: false; D609). Planted:
  check only `.git` → `owned_dir_foreign` red. Size ≈ 40.
  files: crates/pin-toolkit/src/local.rs · verify: TT owned_ && TT listed_child && OPT0 · check: `grep -q 'fn owned_linked_gitdir_foreign' crates/pin-toolkit/src/local.rs` · depends: T2
- [x] V1e2a.T12: Run repositories (D647). `run_candidates(p, roots)`: every project root with a `.git` entry
  (`config::git_entry`); origin read for matching only (`git::origin(root, |_| true)`: capped, the trust decision is
  `owned`, not the read; D648; this reverses T38 M2's "read only after the trust check" rule (`config/mod.rs:1785`)
  for matching only, which S41's warning needs; T39 lists it as a deviation, review L5); host `host_key`, path
  `ProjectPath::parse` (unparseable → no candidate); `shown` =
  `term::escape(clip(walk::shown(cwd, root), TEXT_MAX))`; `foreign` = `!owned && !listed_child`; sorted by root. RED:
  `run_candidates_by_origin`, `run_candidates_skip_loose_and_unparseable`, `run_candidate_foreign_marked`,
  `run_candidate_shown_escaped` (a root named with ESC and LF), property `run_candidates_order_independent`. Size ≈ 40.
  files: crates/pin-toolkit/src/local.rs · verify: TT run_candidate && OPT0 · check: `grep -q 'fn run_candidates_order_independent' crates/pin-toolkit/src/local.rs` · depends: T11
- [x] V1e2a.T13: Children of listed group folders (D647; D606, D609, D537; S33). `GroupScan::children(p, cwd, folder)`:
  scanned once per run per folder (cache), direct entries only, `symlink_metadata` a directory (a symlink is skipped),
  with a `.git` entry; at most `GROUP_SCAN_MAX` = 2048 entries in name order (more → one `verbose` note naming the folder
  and the count, the rest ignored; the cap bounds the per-child probes — `.git` lstat, owner, origin read — not the
  listing: `read_dir` lists every name for the name order, review L7); each child as T12 (origin, `shown`, `foreign`; a child of a listed folder is never
  `foreign`, D648). Only `ProjectEnv.group_dirs` folders are scanned (empty in CI by default, PD33). RED:
  `group_children_direct_only`, `group_children_symlink_skipped`, `group_children_unlisted_folder_never_scanned` (a chain
  folder below a listed one, D609), `group_children_cap_note`, `group_children_scanned_once` (a counter in the cache).
  Planted: follow symlinks (`metadata`) → `group_children_symlink_skipped` red. Size ≈ 45.
  files: crates/pin-toolkit/src/local.rs · verify: TT group_children && OPT0 · check: `grep -q 'fn group_children_unlisted_folder_never_scanned' crates/pin-toolkit/src/local.rs` · depends: T12
- [x] V1e2a.T14: Qualification of a `sources` path (D650; VD48, R8.3-1). `entry_verdict(p, key, written, base, listed)`:
  `local_dir`, `canonicalize` of its result (the one canonicalisation, D649 rev. 2; missing → `NotCheckout`), a `.git` entry, origin path equal to `key` (case-insensitive;
  host any: it becomes the file host, D652), else `NotCheckout`; `!owned && !listed_child` → `Foreign`; `Ok` carries
  `kind: Sources`, `shown` empty (never printed). RED: `sources_path_checkout_ok`, `sources_path_wrong_origin`,
  `sources_path_no_git`, `sources_path_missing_dir`, `sources_path_foreign`, `sources_path_relative_to_its_file`.
  Planted: skip the origin comparison → `sources_path_wrong_origin` red. Size ≈ 40.
  files: crates/pin-toolkit/src/local.rs · verify: TT sources_path && OPT0 · check: `grep -q 'fn sources_path_wrong_origin' crates/pin-toolkit/src/local.rs` · depends: T13, T10
- [x] V1e2a.T15: Wiring (D640). `local::copies(p, cwd, run, scan, env_group_dirs, listed, eff_sources) -> LocalCopies`:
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

### Serial F — the follow phase reads local copies (worktree `v1e2a`; T16–T21; legs F1 T16–T18, F2 T19–T20b, F3 T21)

Serial F has seven tasks: it runs on the base worktree, not as a parallel lane (the ≤ 6 rule is for lanes G, O,
A1–A4); each leg has ≤ 3. Every F task's verify runs `TT ''` too: from T17 on the toolkit's tests see the route (D661).

- [x] V1e2a.T16: `Ctx` reads local copies (D653; VD43). `Ctx` implements `Locate`: one `git::read_at::Repo` per
  canonical directory per run (memo), `locate` memoised by (dir, ref as written, file); `Ctx::local_file(copy, located)`
  memoised by (dir, blob id): `blob`'s text or `NotRead::Unreadable(TOO_LARGE | NOT_UTF8)`. Without feature `local`:
  `Locate` answers `NotFound(NoCheckout)`. `gix` I/O blocks inside the async phase (current-thread runtime,
  `pin-toolkit/src/lib.rs:1094`): harmless while `route` and `local_file` run outside any awaited request; revisit in
  V1e-2b (review N1). RED (`run/remote.rs` tests): `ctx_repo_opened_once`, `ctx_locate_memo`,
  `ctx_local_file_too_large`. Size ≈ 45.
  files: crates/pin-core/src/run.rs, crates/pin-core/src/run/remote.rs · verify: TC ctx_ && TT '' && OPT0 · check: `grep -q 'fn ctx_repo_opened_once' crates/pin-core/src/run/remote.rs` · depends: Join A
- [x] V1e2a.T17a (split off T17, size): the texts of source (1), `entry_not_checkout`, `entry_foreign`, `local_miss`
  with `LocalAt` and `LocalWhy` (§F.6; D646, D650, D654). RED: `entry_verdict_texts_as_in_f6`,
  `local_miss_texts_as_in_f6`.
  files: crates/pin-core/src/follow.rs · verify: TC texts_as_in_f6 && OPT0 · check: `grep -q 'fn local_miss_texts_as_in_f6' crates/pin-core/src/follow.rs` · depends: T16
- [x] V1e2a.T17: Route source (1), a `sources` path (D650, D651, D658, D661, D666; S32, S64).
  `route(env, loc, e, in_followed_file, pass)` (§F.3): `Pass::Local` runs (1)–(3) and stops before (4) (`read: None`
  when no local source served or ended the want); `Pass::Api { local }` runs (4) only. Until T20b the phase calls
  `Local` then `Api` on the same alternative (rev. 1's behaviour). A local entry → its verdict: `NotCheckout` → warning
  `entry_not_checkout` (class `follow`; no `<local>`: no copy was tried), `Foreign` → `entry_foreign` (class `trust`)
  and `first_miss` = `local copy of sources entry <K> (<layer> config) is owned by another user` (D666), then the next
  source; `Ok(copy)` → `locate` → `Read::Local`; a miss → `<local>` and the next source; `LOCAL_LATER` removed; a URL
  entry as V1e-1b (used → wins over local copies; passed over → next source). `Routed` gains `warns`, `notes`, `local`,
  `first_miss`; `route` takes `loc: &dyn Locate` (its caller `routed` passes `ctx`, and emits `warns` through
  `Ctx::warn_local_once(class, text)`, deduplicated by text). RED: `route_local_entry_read`,
  `route_local_entry_not_checkout_warns`, `route_local_entry_foreign_trust`, `route_local_entry_miss_then_api`,
  `route_url_used_wins_over_copies`, `route_url_off_then_copies`. Planted: skip the verdict (read any `Ok`-less entry)
  → `route_local_entry_not_checkout_warns` red. Size ≈ 50 (split T17b for the `Ctx` plumbing if over).
  **Permitted changes (D658, D661; every test that asserts `LOCAL_LATER` changes in this commit, so no commit has a red
  test; T0's grep confirms the list):**
  1. pin-core `follow.rs` `route_local_passed_over` (V1e-1b T4, l.830): `r.warns == [(Follow,
     entry_not_checkout(&local))]` and `r.note == None` instead of `not_used(&local, LOCAL_LATER)` (l.848).
  2. `tests/sources_config.rs` `vd74_notes_name_entry_only` (l.526), case `"local"` (l.570–575): the line says
     `sources entry teama/ci-lib (global config): not a checkout of teama/ci-lib`; the leak checks unchanged.
  3. `tests/sources_config.rs` `global_local_path_noted_not_read` (l.948) → `global_local_path_not_a_checkout`: the
     canary folder gives the S32 warning, the next source decides (`no local copy; api-includes = false`), the canary
     in no output, no file under it read but `.git` probes; its doc comment (l.942) follows.
  4. `tests/group_config.rs` `group_sources_entries` (l.798), local part (l.826–836): the warning `sources entry
     teama/ci-lib (group config): not a checkout of teama/ci-lib` instead of the note; `canary` in no output
     (unchanged); its doc comment (l.794, "not read in this version") follows. D593's *read* of a group path is T26b's
     (review M2).
  5. `tests/sources_guard.rs` `guard_sources_note_no_followed_spelling` (l.573), case `some/local` (l.596): the one
     `sources entry` line is the warning `sources entry teamA/lib (global config): not a checkout of teamA/lib` (the
     key as written, never `TEAMA`); the JSON clause also scans texts with `not a checkout`; `files_api().len() == 2`
     stays (the nested want falls through to the API).
  6. V1e-1c `tests/anyway_residuals.rs` `local_reason_is_no_local_copy`: its `LOCAL_LATER` clause **becomes** the D650
     warning (keeps the coverage, review L8); its `no local copy` clause stays (no copy tried, D654).
  7. pin-core `run/pass/follow.rs` `phase_sources_order_independent` (found in T17: it counts the note, so T0's grep for
     its text missed it; main 2026-12-23): `notes.len()` is 1, not 2, and the warnings hold `sources entry c/d
     (repository config): not a checkout of c/d`; the comparison over three orders stays.
  files: crates/pin-core/src/{follow.rs,run.rs,run/pass/follow.rs}, crates/pin-toolkit/tests/{sources_config.rs,group_config.rs,sources_guard.rs,anyway_residuals.rs} · verify: TC route_ && TT '' && OPT0 · check: `! grep -rq 'LOCAL_LATER\|not read in this version' crates` · depends: T16
- [x] V1e2a.T18: Route sources (2) and (3) (D651; VD39, VD49, S41). After source (1), `env.local.candidates(want host,
  want project)`: a `foreign` candidate → one `trust` warning per directory (`foreign_copy(shown)`) and `<local>` if it
  is the first miss; else `locate`: hit → `Read::Local`, miss → `<local>` (first only) and the next candidate; then (4)
  `admit`. RED: `route_run_repo_before_group`, `route_candidate_other_host_skipped`, `route_foreign_candidate_warns_next`,
  `route_listed_child_read`, property `route_local_hit_never_api` (∀ envs with `api_includes` on and a hitting candidate:
  `Via::Local`). Planted: (2) before (1) — a candidate before a used URL entry → `route_url_used_wins_over_copies` red;
  API before candidates → `route_local_hit_never_api` red. Size ≈ 45.
  files: crates/pin-core/src/follow.rs · verify: TC route_ && TT '' && OPT0 · check: `grep -q 'fn route_local_hit_never_api' crates/pin-core/src/follow.rs` · depends: T17
- [x] V1e2a.T19: `<local>` in every reason (D654; V §6.1 L2, S42, V1e-1c D500). `admit_with(env, e, local)`; the texts
  `not_read_off`, `invalid_path`, `moved`, `not_allowed`, `not_allowed_for` take `<local>`, and the consts keep their
  `no local copy` values (`NOT_READ_OFF == not_read_off(NO_LOCAL_COPY)`); the phase rewrites a read's
  `no local copy; …` tail with the want's `<local>` (`relocal`, §F.4). RED: `local_reason_first_miss`,
  `local_reason_none_tried_is_no_local_copy`, `local_reason_sources_names_entry` (never the directory, R8.3-1),
  `local_reason_dir_escaped`, property `local_reason_closed_set` (∀ generated miss sequences: `<local>` ∈ §F.6's forms,
  and `no local copy` iff no candidate was tried), `consts_equal_no_local_copy_forms`, `local_reason_sources_foreign`
  (D666: a foreign `sources` checkout gives `local copy of sources entry teama/ci-lib (global config) is owned by
  another user`, as an automatic one gives `local copy lib is owned by another user`; review L3),
  `local_unusable_noted` (D662, V §5.3, S42: an `Unusable(*)` miss adds to `Routed.notes` the `verbose` note
  `<miss>; it is passed over`, e.g. `local copy lib uses reftable; it is passed over`; the phase emits it through
  `note_follow_text_once`, so once per text whatever later source serves the want; review M1). Planted: report the last
  miss → `local_reason_first_miss` red; drop the note → `local_unusable_noted` red. Size ≈ 50.
  files: crates/pin-core/src/follow.rs, crates/pin-core/src/run/pass/follow.rs · verify: TC local_reason && TC local_unusable && TC consts_ && TT '' && OPT0 · check: `grep -q 'fn local_reason_closed_set' crates/pin-core/src/follow.rs` · depends: T18
- [x] V1e2a.T20: The phase reads through local copies (D652, D653, D655; VD59 rev. 5, row 74, VD45). A `Read::Local`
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
  files: crates/pin-core/src/run/pass/follow.rs, crates/pin-core/src/follow.rs (`Admitted::local`) · verify: TC phase_local && TT '' && OPT0 · check: `grep -q 'fn phase_local_file_host_is_origin_host' crates/pin-core/src/run/pass/follow.rs` · depends: T19
- [x] V1e2a.T20b: Component alternatives through local copies (D660; VD39; review H1). Today a component is two
  alternatives (`pin-gitlab-ci/src/pipeline/include.rs:293-296`: `templates/N.yml`, then `templates/N/template.yml`) and
  only an `HTTP 404` moves to the next (`run/pass/follow.rs:178-184`); every other `Err` ends the want (`not_read`,
  l.123, l.199), so a local miss of alternative 0 would end it (default) or spend a slot on a 404 before the local hit
  (`--api-includes`). The phase's want state gains `pass: Pass` (§F.4): `Local` first, over the alternatives in order;
  `read: None` on a non-last alternative → the next alternative, still `Local` (no slot, no request); on the last →
  `stage = 0`, `Pass::Api { local }` with `local` = the want's first miss over all alternatives in (alternative,
  source) order (= alternative 0's first miss: every alternative has the same host, project and ref), else
  `no local copy`; the API pass then advances on 404 as today. A used URL entry decides in the `Local` pass as
  V1e-1b (the 404 rule unchanged). RED (phase tests, builder repos + wiremock): `phase_component_second_template_local`
  (the copy has only `templates/build/template.yml` at `v1`; default: read from the copy, no request),
  `phase_component_api_only_after_local_misses` (`--api-includes`, the copy has neither: requests in alternative order,
  none before both local misses; the copy has the second: no request), `phase_component_local_reason` (default, both
  miss: `<local>` = `local copy lib has no file templates/build.yml at v1`). Planted: a local miss ends the want (rev.
  1's phase) → `phase_component_second_template_local` red. Size ≈ 25.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_component && TT '' && OPT0 · check: `grep -q 'fn phase_component_second_template_local' crates/pin-core/src/run/pass/follow.rs` · depends: T20
- [x] V1e2a.T21: Same copy for a nested include (D652; V §6.1 "fetched the same way"). A want of a locally read file
  whose alternative names that file's (host, project, ref) is located in the same copy without a new lookup (`routed`'s
  `Via::Local` arm); a miss there goes through `route`. (Rev. 1's permitted test changes moved to T17, D661.) RED:
  `phase_nested_local_same_copy`, `phase_nested_project_other_copy_by_origin`. Size ≈ 20.
  files: crates/pin-core/src/run/pass/follow.rs · verify: TC phase_nested && TT '' && OPT0 · check: `grep -q 'fn phase_nested_local_same_copy' crates/pin-core/src/run/pass/follow.rs` · depends: T20b

- [x] V1e2a.T21b: The include limit without a switch (D695; found by leg F2). Local reads take slots, so a default run can
  reach the limit; the model then said `is not read (no local copy; api-includes = false)` of an include past it, which
  has no record (D546). `ProjectFiles::limit_reached` (default `false`; `Followed` holds it, `Overlay` answers its
  base's), set by the phase with its limit warning; the plugin's `external_cause` asks it before the switches. RED:
  `limit_reached_by_local_reads_is_the_reason` (a whole run; new `tests/local_sources.rs` with T22's scene helper),
  `unrecorded_past_limit_is_limit_whatever_the_switches`, `phase_local_limit_told`, `limit_reached_through_overlay`.
  Planted: `Overlay` keeps the default; the per-file cap (D546) not told. Size ≈ 25.
  files: crates/pin-core/src/{files.rs,run/pass/follow.rs}, crates/pin-gitlab-ci/src/pipeline/{load.rs,merge.rs}, crates/pin-gitlab-ci/tests/externals.rs, crates/pin-toolkit/tests/local_sources.rs · verify: TC limit_ && TG unrecorded_ && TT '' && OPT0 · check: `grep -q 'fn limit_reached' crates/pin-core/src/files.rs` · depends: T21

GATE, DRIFT, NIX after T21 (the behaviour change is complete here; T17 starts it, with every changed test, D661).

### Serial — first end-to-end runs and reviews

- [x] V1e2a.T22: S21 end to end (VD39 (2), D651). New `tests/local_sources.rs` with a scene helper (builder repos
  under `.tmp`, `support::run_group`): group folder with `app` and `lib` (origin `https://gitlab.example.com/teama/ci-lib.git`),
  `app` includes `{project: teama/ci-lib, file: build.yml}`; run over the folder: `lib` read at `refs/remotes/origin/HEAD`;
  the `TAG` row `skipped ($TAG is also used at teama/ci-lib:build.yml:7 (script))`; GitLab log empty; `-v` note
  `include teama/ci-lib:build.yml is read from the local copy lib at refs/remotes/origin/HEAD (<c>)` (c from the
  builder). `s21_with_api_includes_still_local`. Test-only. Planted: API before run repositories (route order) →
  `s21_group_follow` red (a request). Also (reports O2, F2): `sources_paths_from_home_and_config_folder` (D649: a `~/` and a
  relative entry), `foreign_child_of_listed_folder_read` (D648), `nested_includes_read_and_noted` (D652, D655; since
  T24b only the run file's include is noted).
  files: crates/pin-toolkit/tests/local_sources.rs · verify: `cargo test -p pin-toolkit --test local_sources` && OPT0 · check: `grep -q 'fn s21_group_follow' crates/pin-toolkit/tests/local_sources.rs` · depends: T21
- [x] V1e2a.T23: Properties (V §10). In `tests/local_sources.rs`: `local_default_no_request` (∀ local fixture of this
  file, default variant: no GitLab request; S63 extended), `local_checkouts_bytes_unchanged` (∀ run: every file of every
  checkout read, working tree, index and `.git` refs, hash-equal before and after; also with `--update`),
  `local_group_order_independent` (VD43: ∀ permutations of the group folder's repository names: equal stdout and JSON),
  `p5_group_folder_equals_inside_app` (rows of `app` run from the group folder = run inside `app`, S33's shape). Planted:
  followed files marked `in_run` (written) → `local_checkouts_bytes_unchanged` red. As built: that plant writes nothing (a
  pass's edits are written by routed run file only, `run.rs` `file_of`), so it turned `p5_group_folder_equals_inside_app`
  red instead; `local_checkouts_bytes_unchanged` was seen red with a write to the working tree and one to `.git/index`.
  files: crates/pin-toolkit/tests/local_sources.rs · verify: `cargo test -p pin-toolkit --test local_sources` && OPT0 · check: `grep -q 'fn local_checkouts_bytes_unchanged' crates/pin-toolkit/tests/local_sources.rs` · depends: T22
- [x] V1e2a.T24: CHECKPOINT REVIEW (fresh read-only subagent, `review` card): diff `BA..HEAD` against §C–§F, §E. Output
  `$RD/checkpoint-1.md`; fixes `T24a…` (RED first, spot check each), decisions from D667 (D660–D666 are the plan
  review's, §P; past D669 main assigns the next block, outline §6).
  files: — · verify: review file exists, verdict line · check: — · depends: T23
- [x] V1e2a.T25: SECURITY REVIEW (∥ T24; Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`).
  Scope: §G.2 S1–S14; local file reads (what can be read, by whom, at which ref); symlinks (candidate folders, `.git`
  entries, tree entries, `sources` paths, `trusted-groups` entries); ownership and git dir trust through the D182 seam
  (TOCTOU between `owned` and `open`); `gix` on hostile repositories (config, includes, alternates, refs, packs, sizes);
  `<dir>` and entry texts in every sink; file host of local reads; the guard over locally read text; the residuals of
  D663 (the race after `git_file_ok`, delta bases, `gix`'s missing overall memory limit), replace refs (D664), the
  `|_| true` origin reads of foreign checkouts (T12, review L5), `commondir` handling (D665). Output
  `$RD/security-review-1.md`; fixes `T25a…` (RED first, spot check each).
  files: — · verify: review file exists, verdict line · check: — · depends: T23

- [x] V1e2a.T24a: (checkpoint M1; the security review's open point) `external_ok` runs per address and text: `charged` is
  keyed by the address and the copy's blob id. A read whose recorded address already has a file shares that file's text
  and is not checked again (one check per file, D478). RED `phase_head_ref_and_copy_each_checked` (both texts, both
  orders): the second text got the first one's `Ok`.
  files: crates/pin-core/src/{files,run/pass/follow}.rs · depends: T24, T25
- [x] V1e2a.T24b: (L1) no read note for a nested include (D655 rev. 2). RED `phase_nested_read_has_no_note`. Changed
  assertions, each of which expected such a note (approved by main): `nested_includes_read_and_noted`,
  `phase_nested_local_same_copy`, `phase_nested_same_copy_names_entry`, `phase_nested_project_other_copy_by_origin`,
  `phase_nested_local_label_escaped` (now `phase_nested_read_has_no_note`), `local_group_order_independent`. The
  escaping of nested labels in rows, notes and warnings stays covered by `row70_nested_label_escaped`.
  files: crates/pin-core/src/run/pass/follow.rs, crates/pin-toolkit/tests/local_sources.rs · depends: T24a
- [x] V1e2a.T24c: (L2) the copies of a project are looked for only when gitlab-ci is routed and `follow` is on. RED
  `group_folder_not_scanned_without_follow`.
  files: crates/pin-toolkit/src/lib.rs, crates/pin-toolkit/tests/local_sources.rs · depends: T24b
- [x] V1e2a.T24d: (N1) the user's own checkout with a `commondir` in `.git` is `cannot be opened`, not another user's. RED
  `own_unreadable_checkout_is_not_foreign`. N2 (`Ctx` not `Sync` with the feature `local`) is dropped: `Ctx` is not `Sync`
  with `oci` or `gitlab` either (`OnceCell`), and `gix` without its feature `parallel` holds `Rc`.
  files: crates/pin-toolkit/src/local.rs, crates/pin-toolkit/tests/local_sources.rs · depends: T24c
- [x] V1e2a.T24e: test `phase_nested_local_same_copy_beats_used_url` (D652). Planted: the includer's copy is not asked → red.
  files: crates/pin-core/src/run/pass/follow.rs · depends: T24d
- [x] V1e2a.T25a: (security review M1) in CI without `--global-config` and `group-config-in-ci` no folder is listed, so
  another user's checkout there is not read (`RunConfig::listed_groups`, the rule of `group_dirs`; PD33, D606). RED
  `ci_foreign_child_not_read_without_opt_in`.
  files: crates/pin-toolkit/src/{config/mod,config/group,lib,project_env}.rs, crates/pin-toolkit/tests/local_sources.rs · depends: T25
- [x] V1e2a.T25b: (M2) the run's lookups share one budget (D697). RED `locate_work_bounded`, `ctx_lookups_bounded_per_run`.
  files: crates/pin-core/src/{git/read_at,follow,run/remote}.rs · depends: T24a
- [x] V1e2a.T25c: (M3) the length of an include's address is limited, and every printed line cuts a label (D698); run files,
  too. RED `externals_long_address_refused`, `externals_address_limits`, `long_local_include_is_the_reason`,
  `follow_labels_clipped_every_line`, `long_nested_names_cut_in_every_line`.
  files: crates/pin-gitlab-ci/src/pipeline/{include,external,merge}.rs, crates/pin-core/src/{follow,run}.rs, tests · depends: T25b
- [x] V1e2a.T25d: (L1) no multi-pack index is used (D699). RED `hostile_fifo_pack` (own and behind alternates; a name that
  leads out of the folder).
  files: crates/pin-core/src/{git/read_at,test_support/repo}.rs · depends: T25c
- [x] V1e2a.T25e: (L2) every object read is checked against its id (D664 rev. 2). RED `forged_object_refused`.
  files: crates/pin-core/src/{git/read_at,test_support/repo}.rs · depends: T25d
- [x] V1e2a.T25f: (L3) `allocLimit` 64 MiB, and a lookup pays for what `gix` does (D696). RED `blob_with_large_delta_base`,
  `locate_work_counts_deltas`, `hostile_delta_chain`; `open_overrides_win` asserts the new limit. The fixture builder
  writes packs.
  files: crates/pin-core/src/{git/read_at,test_support/repo}.rs · depends: T25e
- [x] V1e2a.T25g: (security review 2, F1; M2 was still open) finding and reading files in local copies has a time limit
  behind the count of D697 (D700). RED `locate_time_bounded` (a folder object with 5 MB of empty blocks),
  `ctx_local_time_bounded_per_run`. Changed
  assertion: `local_miss_texts_as_in_f6` (the text of `Spent`).
  files: crates/pin-core/src/{git/read_at,follow,run/remote,test_support/repo}.rs · depends: T25f
- [x] V1e2a.T25h: (F2; M3 was still open) an include entry is built only when it is asked for, and of a followed file the
  phase gets at most 152 wants; the limit warning then says `at least <n>` (D701). RED `externals_alias_list_bounded`,
  `externals_followed_list_cut`, `phase_limit_count_of_cut_file`. Changed assertions (the count or its text):
  `phase_limit_one_warning`, `phase_limit_state_bounded`, `nested_10000_one_warning`.
  files: crates/pin-gitlab-ci/src/pipeline/{include,external}.rs, crates/pin-core/src/{follow,plugin,run/pass/follow}.rs,
  README.md, tests · depends: T25g
- [x] V1e2a.T25i: (F3) an object that cannot be decoded, or is another one, is tried and paid for once (D702). RED
  `damaged_object_paid_once`.
  files: crates/pin-core/src/git/read_at.rs · depends: T25h
- [x] V1e2a.T25j: (F4) `locate_blob_cap_by_header` also checks what the refused lookup costs. Planted: the file is decoded
  before its size is looked at → red.
  files: crates/pin-core/src/git/read_at.rs · depends: T25i
- [x] V1e2a.T25k: (F5) this plan: R9, §J, §F.6, S9, T38's list, D700–D702.
  files: docs/plans/v1e2a-local-sources.md · depends: T25j
- [x] V1e2a.T25l: (security review 3, N1) the lists of `trigger: include:` and `extends:` borrow their texts (D703). RED
  `aliased_trigger_list_is_not_copied`, `aliased_extends_list_is_not_copied` (peak heap, counting allocator).
  files: crates/pin-gitlab-ci/src/pipeline/{structure,mod,occur}.rs, crates/pin-gitlab-ci/tests/budget_memory.rs · depends: T25k
- [x] V1e2a.T25m: (N1, the sweep) the same copies on other paths of a followed file (D703). RED
  `aliased_texts_are_not_copied_per_entry`, `long_name_is_not_copied_per_read`,
  `long_conditional_name_is_not_copied_per_use`, `replaced_values_share_their_job_name`, `started_children_are_kept_once`,
  `forwarded_names_are_paid_by_length`, `uses_of_one_job_stop_at_the_budget`.
  files: crates/pin-gitlab-ci/src/pipeline/{structure,value,merge,occur,mod}.rs, tests as T25l · depends: T25l
- [x] V1e2a.T25n: (N1, the time) a long text is split into names once (D704). RED `shared_text_is_lexed_once` (bytes read);
  guard `shared_text_reads_per_scope_and_position` (planted: the reads kept without the position → red).
  files: crates/pin-gitlab-ci/src/{vars,pipeline/occur,pipeline/value,pipeline/mod}.rs · depends: T25m
- [x] V1e2a.T25o: this plan: D703, D704, R9.
  files: docs/plans/v1e2a-local-sources.md · depends: T25n
- [x] V1e2a.T25p: (security review 4, P1) the names of a text are kept once, shared and paid for (D704). RED
  `names_kept_of_a_text_are_paid_for`, `long_name_is_shared_by_the_lists_that_read_it`.
  files: crates/pin-gitlab-ci/src/pipeline/occur.rs, crates/pin-gitlab-ci/tests/budget_memory.rs · depends: T25o
- [x] V1e2a.T25q: (P2) an anchor nested in an anchor shares what it holds (D705). RED `nested_anchors_share_what_they_hold`,
  `nested_anchor_is_shared_by_its_aliases`; guard `nested_anchor_too_deep_is_noted`.
  files: crates/pin-gitlab-ci/src/pipeline/value.rs, tests as T25p · depends: T25p
- [x] V1e2a.T25r: (the sweep) bindings, their reasons and definitions (D706). RED
  `bindings_of_shared_variables_cost_at_most_55_bytes_per_unit`, `definitions_do_not_copy_their_job_name`,
  `reasons_of_a_run_file_are_cut`.
  files: crates/pin-gitlab-ci/src/{vars,pipeline/structure,pipeline/budget}.rs, crates/pin-core/src/share.rs, tests as T25p · depends: T25q
- [x] V1e2a.T25s: (the sweep) the charts of a script share its text and version (D708). RED `charts_of_a_script_share_its_text`.
  files: crates/pin-gitlab-ci/src/{discover,helm_cmd,helm_oci,script}.rs, tests as T25p · depends: T25r
- [x] V1e2a.T25t: (the sweep) a use pays for its parts, definitions and texts (D707). RED
  `uses_cost_at_most_55_bytes_per_unit`, `reasons_of_uses_are_cut`.
  files: crates/pin-gitlab-ci/src/pipeline/{mod,budget}.rs, crates/pin-gitlab-ci/src/vars.rs, tests as T25p · depends: T25s
- [x] V1e2a.T25u: (the sweep) scalars share their top-level key; one line index at a time (D709). RED
  `a_files_keys_and_lines_are_kept_once`.
  files: crates/pin-gitlab-ci/src/pipeline/{value,occur}.rs, tests as T25p · depends: T25t
- [x] V1e2a.T25v: (the sweep, P4) the weight of a long copy; what `budget.rs` promises (D706). RED
  `long_copies_cost_at_most_55_bytes_per_unit`.
  files: crates/pin-gitlab-ci/src/pipeline/budget.rs, crates/pin-core/src/keys.rs, tests as T25p · depends: T25u
- [x] V1e2a.T25w: (the sweep) the weight of a use, that of V1e-1d's D638 (D707). RED `two_models_of_uses_fit_the_target`.
  files: crates/pin-gitlab-ci/src/pipeline/budget.rs, tests as T25p · depends: T25v
  Fixup (security review 5, M1): a `!reference` of a followed file keeps `<label>:<line>` cut to `TEXT_MAX` (D706). RED `references_do_not_copy_their_file_label`.
  Fixup (security review 5, L1): include-entry targets are known by entry map and key, not by the scalar, which entries share (D705). RED `occ_shared_include_target_is_read_where_no_use`.
- [x] V1e2a.T25x: (time) line ends are read once per file, not once per document, as V1e-1d's e80ff617. RED
  `many_documents_cost_linear_probes`.
  files: crates/pin-gitlab-ci/src/pipeline/{value,load,mod}.rs · depends: T25w
- [x] V1e2a.T25y: (the sweep) a file's whole tree is paid for when it is loaded (D710). RED
  `trees_of_many_files_are_paid_for`.
  files: crates/pin-gitlab-ci/src/pipeline/{budget,load,value}.rs, tests as T25p · depends: T25x
- [x] V1e2a.T25z: this plan: D704 amended, D705–D710, R9, T38's list.
  files: docs/plans/v1e2a-local-sources.md · depends: T25y

**Fork B** (orchestrator; after T23 and every T24x/T25x fix; disk rule: two lanes at a time, A1 ∥ A2, then A3 ∥ A4;
the serial target is deleted first): test-only lanes; each owns one new
test file; repositories are built at run time (no committed fixture folders); helpers live in the lane's file
(`tests/support/mod.rs` untouched). Lane control §G.3.

### Lane A1 — refs, unusable copies, components (`.worktrees/v1e2a-a1`; `tests/local_refs.rs`; T26–T28b, 5 tasks)

- [x] V1e2a.T26: S31 as V l.454 writes it (review M2: rev. 1 used a group-file entry, whose note names no directory,
  contradicting S31). `lib` is a child of the listed group folder (origin `teama/ci-lib`); tag `v1` at c1 holds
  `TAG_READER: echo $TAG` in `build.yml`, the working tree and `HEAD` do not; `app` includes `{project: teama/ci-lib,
  ref: v1, file: build.yml}`: `skipped ($TAG is also used at teama/ci-lib@v1:build.yml:3 (script))`; `-v` note
  `include teama/ci-lib@v1:build.yml is read from the local copy lib at refs/tags/v1 (<c1>)` (names `lib`,
  `refs/tags/v1` and c1). Planted: read the working tree (or `HEAD`) instead of the ref → `s31_local_at_ref` red
  (pinned).
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn s31_local_at_ref' crates/pin-toolkit/tests/local_refs.rs` · depends: Fork B
- [x] V1e2a.T26b: D593's group-file local path is read (main spec D593; V1e-1b §J; review M2). Group folder `g/` with
  the trusted group file `g/.pin-toolkit.toml` `"teama/ci-lib" = "../lib"` (→ `<g>/../lib`, the user's checkout, not a
  listed folder's child, so no automatic candidate); run inside `g/app`, the same include and tag as T26: the row is
  skipped as in T26; the `-v` note `… is read from sources entry teama/ci-lib (group config) at refs/tags/v1 (<c1>)`,
  no directory in any output (R8.3-1); no request. Planted: resolve a group entry against the cwd (`g/app/../lib`,
  missing) → `d593_group_sources_path_read` red (the S32 warning, not read).
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn d593_group_sources_path_read' crates/pin-toolkit/tests/local_refs.rs` · depends: T26
- [x] V1e2a.T27: S42 and its default variant (D511, D643, D654). A sibling with `extensions.refStorage = reftable`, one
  with the blob removed and a promisor remote, one without the ref: with `--api-includes` one Files API request each;
  default: `skipped (include <label> is not read (local copy <dir> uses reftable; api-includes = false))` (resp.
  `lacks an object (partial clone)`, `has no v1`), the same text in the `-v` note and the JSON reason, never
  `no local copy`; with `--api-includes` (`s42_api_variant_notes_copy`, D662, review M1) the `-v` note `local copy <dir>
  uses reftable; it is passed over` (resp. `lacks an object (partial clone)`) once each, before the request. Planted:
  `<local>` = `no local copy` for an unusable copy → `s42_default_names_copy` red; drop the passed-over note →
  `s42_api_variant_notes_copy` red.
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn s42_api_variant_notes_copy' crates/pin-toolkit/tests/local_refs.rs` · depends: T26b
- [x] V1e2a.T28: S43's local-copy variant (VD54) and caps. A sibling's `build.yml` whose alias expansion exceeds the node
  budget: `could not be read (too large)`, its pipeline's uses skipped; a blob over 1 MiB: the same, no API request
  (`local_blob_over_cap_no_fallback`). Planted: skip `external_ok` for local reads → `s43_local_too_large` red.
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn s43_local_too_large' crates/pin-toolkit/tests/local_refs.rs` · depends: T27
- [x] V1e2a.T28b: A component through a local copy end to end (D660; review H1). Sibling `lib` (origin
  `teama/ci-lib`) holds `templates/build/template.yml` (only the second alternative) at tag `v1` with `script: echo
  $TAG`; `app` includes `component: gitlab.example.com/teama/ci-lib/build@v1`: default → read from `lib`, the `TAG` row
  skipped by the component's use, no request (`component_second_template_local`); `--api-includes` → still no
  request. Planted: a local miss of alternative 0 ends the want → `component_second_template_local` red.
  files: crates/pin-toolkit/tests/local_refs.rs · verify: `cargo test -p pin-toolkit --test local_refs` && OPT0 · check: `grep -q 'fn component_second_template_local' crates/pin-toolkit/tests/local_refs.rs` · depends: T28

### Lane A2 — qualification and trust (`.worktrees/v1e2a-a2`; `tests/local_trust.rs`; T29–T31)

- [x] V1e2a.T29: S32 (VD48, R8.3-1). Global `"teama/ci-lib" = "<dir>"`, the directory's origin `teama/other`: warning
  `sources entry teama/ci-lib (global config): not a checkout of teama/ci-lib` (the directory in no output); with
  `--api-includes` one request; default: the warning, no request, S22's default row. Planted: skip the origin check →
  `s32_wrong_origin_not_read` red (no request, no warning).
  files: crates/pin-toolkit/tests/local_trust.rs · verify: `cargo test -p pin-toolkit --test local_trust` && OPT0 · check: `grep -q 'fn s32_wrong_origin_not_read' crates/pin-toolkit/tests/local_trust.rs` · depends: Fork B
- [x] V1e2a.T30: S41 (VD49, D648; `support::run_group_seamed`). A run repository `lib` whose `.git` the seam reports
  foreign, outside any listed folder: `trust` warning `local copy lib is owned by another user; it is not read`, with
  `--api-includes` the API asked; the same checkout as a child of a listed folder: read, no warning; a `sources` path to
  a foreign checkout: the `trust` warning `sources entry teama/ci-lib (global config): owned by another user` and, by
  default, the row reason `local copy of sources entry teama/ci-lib (global config) is owned by another user;
  api-includes = false` (D666, review L3). Planted: accept a foreign checkout outside the listed folders →
  `s41_foreign_outside_not_read` red.
  files: crates/pin-toolkit/tests/local_trust.rs · verify: `cargo test -p pin-toolkit --test local_trust` && OPT0 · check: `grep -q 'fn s41_foreign_outside_not_read' crates/pin-toolkit/tests/local_trust.rs` · depends: T29
- [x] V1e2a.T31: S64 (VD66, D651). Global URL entry `"teama/ci-lib" = "https://gitlab.example.com/teama/ci-lib"` and a
  sibling in the listed group folder: default → the note `… is not used (api-sources = false)`, the sibling read, no
  request; `--api-sources` → one request to `gitlab.example.com`, the sibling not read (no read note). Planted: use the URL
  with `api-sources` off → `s64_default_reads_sibling` red.
  files: crates/pin-toolkit/tests/local_trust.rs · verify: `cargo test -p pin-toolkit --test local_trust` && OPT0 · check: `grep -q 'fn s64_default_reads_sibling' crates/pin-toolkit/tests/local_trust.rs` · depends: T30

### Lane A3 — file host, guard, hostile folders (`.worktrees/v1e2a-a3`; `tests/local_host.rs`; T32–T34)

- [x] V1e2a.T32: S53 and row 74 (VD59 rev. 5, D652). Fixture `file-host-local-copy` built at run time: origin
  `https://evil.example.com/a/p.git`, repository `gitlab-hosts = ["evil.example.com"]`, primary `gitlab.example.com`
  (global `[hosts]`), global `"teama/ci-lib" = "<checkout>"` whose origin is `gitlab.example.com/teama/ci-lib`; its
  `vars.yml` at `origin/HEAD` includes `{project: teama/shared, file: x.yml}`; wiremock for both hosts. `--api-includes`:
  `vars.yml` from the checkout, the nested request to `gitlab.example.com` only, none to `evil`; default: no request to
  either, the nested include `is not read (no local copy; api-includes = false)`. The `--api-includes` assertion is
  positive: exactly one request, to `gitlab.example.com`, for `teama/shared:x.yml` (review L2: under VD71 `evil`, in the
  repository's `gitlab-hosts` only, is not allowed, so the plant would send nothing to `evil` and only a "none to
  `evil`" check would stay green). Variant `s53_nested_to_origin_host_evil_enabled`: `evil.example.com` also in the
  global `[hosts]` with `kind = "gitlab"` and `remote-reads = true`, so the plant reaches it (V §10 rev. 5's plant):
  still exactly one request, to `gitlab.example.com`. Planted: the include's host as the local file's host →
  `s53_nested_to_origin_host` red (no request to `gitlab.example.com`) and `s53_nested_to_origin_host_evil_enabled` red
  (`evil` gets the request).
  files: crates/pin-toolkit/tests/local_host.rs · verify: `cargo test -p pin-toolkit --test local_host` && OPT0 · check: `grep -q 'fn s53_nested_to_origin_host' crates/pin-toolkit/tests/local_host.rs` · depends: Fork B
- [x] V1e2a.T33: Guard and texts through local reads (VD47, VD62, R8.3-1, D654). A sibling's followed texts carry
  `glpat-secret` in values, names and image hosts (`:443`, case, trailing dot): `assert_no_marker` on default, `-v`,
  `--debug`, `--json`, `--check`, `--update` (`guard_local_markers_every_sink`); a sibling folder named with ESC and LF:
  every sink shows the escaped form (`local_dir_escaped_every_sink`); a `sources` path's directory in no output
  (`sources_path_dir_never_printed`, `config show` excepted). Planted: treat locally read files as run files →
  `guard_local_markers_every_sink` red.
  files: crates/pin-toolkit/tests/local_host.rs · verify: `cargo test -p pin-toolkit --test local_host` && OPT0 · check: `grep -q 'fn guard_local_markers_every_sink' crates/pin-toolkit/tests/local_host.rs` · depends: T32
- [x] V1e2a.T34: Hostile folders end to end (§G.2 S4, S8). In a listed group folder: a symlink child to a checkout of
  `teama/ci-lib` (skipped), a child whose `.git` is a symlink to a foreign `.git` (seam: link owner, read only if the
  link is the user's: the D182 rule), a checkout whose `build.yml` is a tree symlink entry (`has no file`), a checkout
  with an `alternates` loop (bounded); none reads outside the checkout's objects, each `<local>` as §F.6. Planted:
  `metadata` instead of `symlink_metadata` in the scan → `hostile_symlink_child_skipped` red.
  files: crates/pin-toolkit/tests/local_host.rs · verify: `cargo test -p pin-toolkit --test local_host` && OPT0 · check: `grep -q 'fn hostile_symlink_child_skipped' crates/pin-toolkit/tests/local_host.rs` · depends: T33

### Lane A4 — group folders (`.worktrees/v1e2a-a4`; `tests/local_group.rs`; T35–T36)

- [x] V1e2a.T35: S33 (VD39 (3), M1). S21's folder in `trusted-groups`, run inside `app` only: same rows as S21; `lib`
  read from the group folder; no API request; with `--config F` (D537) the same. Planted: siblings only among run
  repositories → `s33_sibling_from_group_folder` red (not read).
  files: crates/pin-toolkit/tests/local_group.rs · verify: `cargo test -p pin-toolkit --test local_group` && OPT0 · check: `grep -q 'fn s33_sibling_from_group_folder' crates/pin-toolkit/tests/local_group.rs` · depends: Fork B
- [x] V1e2a.T36: Listed folders only (D606, D609, PD33). Nested entries `["<g>", "<g>/x/sub"]`: children of `<g>` and of
  `<g>/x/sub` are siblings, children of the unlisted `<g>/x` are not (`only_listed_folders_children`); a checkout two
  levels below a listed folder is not one (`grandchild_not_sibling`); `CI=true` with `--global-config G` (PD44: in CI
  only a named global config is read) whose `trusted-groups` lists `<g>` and which maps a `sources` path, and no
  `group-config-in-ci`: no group sibling (`group_dirs` empty, PD33), the global `sources` path still read
  (`ci_no_group_siblings`; review L1: rev. 1's "without a named global config" cannot read a global path). Planted: scan every chain folder →
  `only_listed_folders_children` red.
  files: crates/pin-toolkit/tests/local_group.rs · verify: `cargo test -p pin-toolkit --test local_group` && OPT0 · check: `grep -q 'fn only_listed_folders_children' crates/pin-toolkit/tests/local_group.rs` · depends: T35

**Join B** (orchestrator): merge A1–A4 in order; GATE, DRIFT, NIX; remove the lane worktrees, branches and targets.

### Serial close

- [x] V1e2a.T37: ACCEPTANCE SWEEP. Re-plant every §E and §G.2 plant (one at a time, scratch branch), red seen, reverted;
  GATE NIX DRIFT DENY STATIC OPT0 SPEC0; no `build-up: V1e2a` marker; visibility greps (`gix::` only in
  `crates/pin-core/src/git/read_at.rs` and `test_support/repo.rs`; `pub(crate) fn route`; `pub(crate) trait Locate`;
  `git_dirs(` called in `pin-toolkit/src/local.rs` and `git/read_at.rs`, `linked_git_dirs(` not in `local.rs`, D665);
  `assert_no_marker` ≥ 1 per test of `tests/local_*.rs` that reads a followed file; release size delta vs T0's BA size
  recorded (the first meaningful one, review L6); STATIC's binary run once (`result/bin/pin-toolkit --version`);
  every box ticked; log `$RD/acceptance-1.md`.
  files: docs/plans/v1e2a-local-sources.md (boxes) · verify: GATE && NIX && DENY && STATIC && OPT0 && SPEC0 · check: `! grep -q '^|.*\[ \]' docs/plans/v1e2a-local-sources.md` · depends: Join B
- [x] V1e2a.T38: README. "Behaviour changes (V1e-2a)" (§D); "Project sources" (local paths: global and trusted group
  files, the base folder, `~/`; what qualifies; ownership; siblings only in listed folders; refs and the default branch;
  unusable copies; components try both template paths locally first; `<local>` texts; the file host of a local copy;
  a relative path is relative to the config file's folder as written, a linked config file's own folder, not the link
  target's; the V1e-1b sentence that local paths are "not read in this version" replaced, `grep -n 'not read in this
  version' README.md`); Security (what a local read can read; symlinks; ownership vs git's `safe.directory`, root
  accepted as D182; run repositories are trusted as the run is; git files that are not regular files are refused,
  replace refs ignored, objects checked against their ids; residual: a git file swapped after its check, and the time a
  pack can cost, planted or from `git clone`, R9). From checkpoint 1 and security review 1: the source order with two clones of a project in
  nested listed folders (L3, D647 kept: a run over the outer folder reads the clone that is a repository of that run, a run
  inside the project the clone in the innermost listed folder, so rows can differ); the limits of D696–D698 and
  D700–D702 (per run 1 GiB decoded to find files and 60 s to find and read them, 64 MiB per object, addresses, 151 includes
  per included file; what a run does at each: `is not searched (…)`, `at least <n>`); in CI without the opt-in `trusted-groups` accepts no foreign checkout
  (T25a); read notes only for a run file's includes (D655 rev. 2). Security review 4, P4: the texts on `limits.project-units`
  ("about 25 B of heap" per unit; two models "within about 0.5 GB") hold for usual files; a hostile followed file reaches
  about 50 B per unit (40 after the merge with V1e-1d), 1.3 GB for a run at the default (R9). N3: the test doc `not read until V1e-2` in
  `config/global.rs`. Security review 5, L2: say that image-heavy templates need up to 69 % more units than before, so a
  project near the limit may now exceed it and must raise `limits.project-units`. RED: `tests/readme_keys.rs`
  `readme_behaviour_changes_v1e2a`; `scripts/check-readme-anchors.sh`.
  files: README.md, crates/pin-toolkit/tests/readme_keys.rs · verify: TT readme_ && bash scripts/check-readme-anchors.sh · check: `grep -q 'Behaviour changes (V1e-2a)' README.md` · depends: T37
- [x] V1e2a.T39: CLOSE-OUT. Main spec §12 rows D640–D659 (+ D660–D669 used); §14.1 "V1e-2a close-out" (built; deviations
  D641 (`locate`/`blob` beside `read_at`), D645 (own tree walk instead of V §5.3's `lookup_entry_by_path`, review N2),
  D648 (D182's predicate, listed-child exception), D649 rev. 2 (the base folder is not canonicalised), D651
  (`LocalCopies` beside the V1e-1b slot pair instead of V §5.3's single map), D654 (`<dir>` of a `sources` path), D660
  (component alternatives: local first over all), D643/D645 texts, the `|_| true` origin read of foreign checkouts for
  matching (T12, reverses T38 M2's rule for that use, review L5); carry-overs to V1e-2b: `check-upstream`, N1 widening
  per the owner, `gix` I/O blocking in the async phase (review N1)). V spec text (review M6, §L L3, L7): VD49 and V
  §6.1 "A local source qualifies" (l.1533–1536) say "current user or root" instead of "uid = euid" and "a direct child
  of a listed `trusted-groups` folder" instead of "inside a `trusted-groups` folder" (per D648 as the owner confirms it
  through main; if the owner refuses, main reopens D648 before T39); V §6.1 L2's `<local>` list gains `has no file
  <file> at <ref>`, `cannot be opened`, `lacks an object` and the `of sources entry <K> (<layer> config)` form. V §15.1
  row 12 "V1e-2a built"; V §10 coverage gap ticked for STATIC; outline `docs/plans/v1e2-outline.md` §1 ticked. SPEC0
  ends here.
  files: docs/superpowers/specs/2026-11-09-pin-toolkit-design.md, docs/superpowers/specs/2026-11-12-variable-resolution-design.md, docs/plans/v1e2-outline.md · verify: TT readme_keys · check: `grep -q 'V1e-2a close-out' docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` · depends: T38
- [x] V1e2a.T40: FINAL REVIEW (Opus, `model: "anthropic/claude-opus-5-5"`, read-only, scratch under `.tmp/`): `BA..HEAD`
  against this plan, the spec rows of §E and main's brief. Output `$RD/final-review-1.md`; fixes `T40a…` (RED first,
  spot check each; decisions as T24).
  files: — · verify: verdict approve · check: — · depends: T39
- [x] V1e2a.T40a: final review fixes, docs only (`$RD/final-review.md`: README findings 1, 2, 6–8; spec rows D668, D669
  (4); computed `CI_*` include addresses as a README limitation and a carry-over (3, no code)); rebased onto `main`
  `a550f18f` (D761; 5). Left open: the `trusted-groups` description in `keys.rs` and `global.schema.json` (code).
  files: README.md, the two specs · verify: `bash scripts/gate.sh` · check: `bash scripts/check-readme-anchors.sh` · depends: T40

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

**A.2 Touch points at BA `d204f365`** (corrected by T0).
- pin-core `src/git.rs`: `Refused` l.85 (matched exhaustively at `pin-toolkit/src/ignore_files.rs:290`;
  listed in the test table `pin-core/src/policy/own_path.rs:378`), `origin` l.119 (trusted closure, D182), `linked_git_dirs` l.168 (`None` for a `.git`
  directory, l.170), `read_capped` l.208 (private; refuses FIFOs, devices, > `GIT_FILE_CAP`), `origin_url` l.260, tests
  l.291 (`mkfifo` l.605); `GIT_FILE_CAP` l.107; Files API cap `gitlab/files_api.rs` `MAX_FILE` l.10 (1 MiB).
- `src/follow.rs`: `Slot` l.62, `Source` l.69 (`Local { path }` l.71), `SourceEntry` l.77, `Sources` l.87, `entry` l.105,
  `Via` l.116, `Admitted` l.178–211, `NotRead` l.214, `admit` l.230, `admit_as` l.236, `same_source` l.245, `admit_on`
  l.268, `Routed` l.302, `route` l.313 (`LOCAL_LATER` arm l.333), `in_resolve_set` l.369, texts l.380–483
  (`NOT_READ_OFF` l.380, `INVALID_PATH` l.381, `MOVED` l.382, `not_allowed` l.411, `not_allowed_for` l.416, `LOCAL_LATER`
  l.448), doc tests l.124–176 (`sources_types_are_public` constructs `Source::Local { path }`: unchanged, D651).
- `src/run/pass/follow.rs`: `phase` l.41–224 (routing l.102 and l.123, slot l.131, read l.140–145, `insert_as` l.166–171,
  the 404-only alternative advance l.178–184 (D459), `MOVED` rewrite l.192), `routed` l.228–252, `not_read` l.321, `NOTE_PREFIX` l.337, `unread_notes` l.346; tests l.385 ff.
- `src/files.rs`: `insert` l.275, `insert_as` l.298, `push` l.322. `src/run/remote.rs`: `file_key` l.14, `gitlab_file`
  l.27, `read_file` l.39. `src/run.rs`: `Ctx` (files memo), `warn_follow_once` l.929, `note_follow_once` l.945, `note_follow_text_once` l.956.
- `src/plugin.rs`: `ProjectEnv` l.343–375 (`group_dirs` l.373, D606 doc), `Default` l.377–395.
- pin-core `Cargo.toml` features l.8–15; `src/test_support.rs`.
- pin-gitlab-ci `src/pipeline/include.rs:293-296`: a component = two alternatives (`templates/N.yml`,
  `templates/N/template.yml`); D660.
- pin-toolkit `src/project_env.rs` `build` l.22–46, `core_sources` l.52, `insert` l.77, test `build_local_path_kept_unread`
  l.204; `src/lib.rs` `prepared` l.427–490, `project_env::build` call l.504 (`group_dirs` from `Loaded` l.498–502);
  `src/projects.rs` `Project::new` l.51 (origin through `git_trusted`); `src/config/mod.rs` `global_path` l.896,
  `EffSources` l.923, `slot_of` l.931, `Loaded` l.1056, `RunConfig.trusted_groups` l.1568 (canonical), `load_run`
  l.1604, `Owner` l.1672 (`CurrentUser`, `Root`, `Other`), `owner_of` l.1703, `git_entry` l.1779, `git_trusted` l.1787
  (doc l.1785: the origin is read only after the trust check, T38 M2), `git_dir_trusted` l.1795; `src/lib.rs:1094`
  (current-thread runtime); `src/config/value.rs` `SourceValue` l.189,
  `source_value` l.203; `src/config/global.rs` `sources` l.179, l.473; `src/config/group.rs` `~/` l.205,
  `canonical_home`.
- tests: `tests/support/mod.rs` `run_group` l.165, `run_group_seamed` l.180, `origin` l.371, `StubOpts` l.718,
  `run_stub_with` l.729, `assert_no_marker` l.826. Tests asserting the `LOCAL_LATER` note (all change in T17, D661):
  pin-core `follow.rs` `route_local_passed_over` l.830 (assert l.848); `tests/sources_config.rs`
  `vd74_notes_name_entry_only` l.526 (case l.570–575), `global_local_path_noted_not_read` l.948 (doc l.942);
  `tests/group_config.rs` `group_sources_entries` l.798 (doc l.794, assert l.832); `tests/sources_guard.rs`
  `guard_sources_note_no_followed_spelling` l.573 (case l.596); V1e-1c `tests/anyway_residuals.rs`
  `local_reason_is_no_local_copy` l.394 (note l.450).
- group files: `[plugins.gitlab-ci.sources]` is parsed by `config/repo.rs` `parse_as(FileKind::Group)` (l.452), not by
  `config/group.rs` (no `sources` there); `config/mod.rs` `group_layers` l.1891 opens the files and pushes the layers.
- `deny.toml` l.12; `flake.nix` l.22 (`pin-toolkit-static`), l.42 (devShell `cargo-deny`); `nix/checks.nix` l.394 (`deny`).
- T0 inventory: literals without `..`: `ProjectEnv` one (`project_env.rs:31`), `EffSources` none. `LOCAL_LATER` hits =
  T17's list exactly. SNAP0's list stays empty. Three tests run in a repository whose origin one of their includes
  names: `tests/own_path.rs` `remote_read_hosts` l.459 (`a/p` on `gitlab.gnome.org`), `tests/policy.rs`
  `ours_gitlab_server_and_additions_run` (l.360–369, `a/p` on `git.other.example`) and the ignored `tests/live.rs`
  `live_follow_api` l.175. Their `.git` holds only a `config` (no `HEAD`), so from T18 on the copy is `cannot be
  opened`: a `verbose` note (D662) and the `<local>` of a reason, neither asserted there; no expected change.
- T0 toolchain: rustc 1.99.1 (the flake's nixpkgs), not 1.95; no `rust-version`, toolchain file or flake pin names 1.95.
- T0 `gix`: current release 0.91.0, MSRV 1.95 (0.90.0: 1.88); has `core.useReplaceRefs` and
  `gitoxide.objects.allocLimit`, both accepted as `config_overrides` of `Options::isolated()`; `default-features =
  false, features = ["sha1"]` builds, 73 crates not yet in `Cargo.lock` (Linux); `Zlib` is needed by `zlib-rs` and
  `foldhash`, no other new licence.
- T0 baseline: GATE at BA green (3487 tests); release binary at BA 12 884 344 bytes stripped (T37's baseline; 16 588 616
  as built), rustc 1.99.1; 123 GB free with the serial target built.

A.2 verified at BA (`d204f365`, 2026-12-23).

**A.3 Greps T0 runs** (each must hit): `grep -n 'return passed(LOCAL_LATER)' crates/pin-core/src/follow.rs`;
`grep -n 'pub group_dirs' crates/pin-core/src/plugin.rs`; `grep -n 'pub fn linked_git_dirs' crates/pin-core/src/git.rs`;
`grep -n 'fn read_capped' crates/pin-core/src/git.rs`; `grep -n 'pub fn git_trusted' crates/pin-toolkit/src/config/mod.rs`;
`grep -n 'pub trusted_groups: Vec<PathBuf>' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'project_env::build(' crates/pin-toolkit/src/lib.rs`;
`grep -n 'pub struct EffSources' crates/pin-toolkit/src/config/mod.rs`; `grep -n 'Local(String)' crates/pin-toolkit/src/config/value.rs`;
`grep -n 'fn global_local_path_noted_not_read' crates/pin-toolkit/tests/sources_config.rs`; `grep -n 'allow = ' deny.toml`;
`grep -n 'pin-toolkit-static' flake.nix`; `grep -n 'sources_table' crates/pin-toolkit/src/config/repo.rs` (where the
group schema reads `[plugins.gitlab-ci.sources]`; `config/group.rs` has no hit at BA); `grep -rn 'gix' Cargo.lock` (expected: none); `grep -rn 'LOCAL_LATER\|not read in this version' crates` (expected:
exactly the A.2 list of T17's permitted changes plus `follow.rs`'s const and arm; review H2); `grep -n
'templates/{name}/template.yml' crates/pin-gitlab-ci/src/pipeline/include.rs` (D660); `grep -n 'starts_with("HTTP 404")'
crates/pin-core/src/run/pass/follow.rs` (D660); `grep -n 'Root,' crates/pin-toolkit/src/config/mod.rs` (T11's
`owned_root_accepted`).

**A.4 Consumers of the new state.** `ProjectEnv.local` → `follow::route` only. `git::read_at` → `Ctx`'s `Locate` and
`local_file` only. `Layer.dir`, `EffSources.bases` → `local::copies` only. `LocalCopy.shown` → `<local>` texts, the
foreign warning and the read note only.

### §B Approach

**B.1 Data flow.** config layers → `Layer.dir` → fold `EffSources { repo, trusted, bases }` → toolkit `local::copies`
(per project: trusted `Local` entries → `entry_verdict`; run candidates once per run; listed group folders' children
once per folder) → `ProjectEnv.local` → follow phase: `routed` → `route` (§F.3): (1) entry (URL as V1e-1b, or local
verdict → `locate`), (2)/(3) candidates (`locate`) — for every alternative of the want in order (`Pass::Local`) — then
(4) `admit_with(<local>)` in alternative order (`Pass::Api`, D660) → one slot set, one memo, one charge →
batch read (`gitlab_file` or `local_file`) → `insert_as(written key, origin address)` → the model (keys unchanged) →
guard (by file id, unchanged) → step 7 (aliases unchanged).

**B.2 Why here.** Discovery needs the toolkit's `Process` (the D182 owner seam, the cwd for `shown`, `trusted-groups`),
so it stays in the toolkit and pin-core receives verdicts (D640). The source order is a follow-phase concern next to
V1e-1b's `route`. Reading objects is the one `gix` module (R13). The plugin is unchanged: it writes addresses; the
address read (`insert_as`, D476) carries the origin host, which is the whole of row 74.

**B.3 Lane file ownership.**

| Lane | Files (exclusive) |
|---|---|
| 0 | pin-core `git.rs` (T1c `git_dirs`, `git_file_ok`), `git/read_at.rs` (types, `open`), `follow.rs` (vocabulary, T1b; `admit_as` arm), `plugin.rs`; Cargo files, `deny.toml`; toolkit `config/{mod,value}.rs` (fields, stub), `local.rs` (stubs), `lib.rs`, `project_env.rs` (T1's default field, T2's parameter) |
| G | pin-core `git/read_at.rs`, `git.rs` (`read_capped` visibility, T7), `test_support.rs`, `test_support/repo.rs` |
| O | toolkit `local.rs`, `config/{value,mod,global,group}.rs`, `lib.rs`, `project_env.rs` |
| serial F | pin-core `follow.rs`, `run.rs`, `run/remote.rs`, `run/pass/follow.rs`; toolkit tests `sources_config.rs`, `group_config.rs`, `sources_guard.rs`, `anyway_residuals.rs` (permitted changes, T17, D661) |
| serial | `tests/local_sources.rs` |
| A1–A4 | `tests/local_refs.rs`, `tests/local_trust.rs`, `tests/local_host.rs`, `tests/local_group.rs` |
| close | README, `tests/readme_keys.rs`, specs, outline |

### §C Decisions (D640–D659; overflow D660–D669, D695–D710)

| # | Choice | Rationale | Rejected alternative, why |
|---|---|---|---|
| D640 | The toolkit discovers and qualifies local copies (ownership through the D182 seam, `shown` from the cwd) and hands pin-core a `LocalCopies` index in `ProjectEnv.local`; pin-core routes and reads | the owner seam and the cwd live in `Process`; pin-core stays generic and pure over its inputs (V §3) | discovery in pin-core: needs `Process::owner_check` and the cwd; a lazy trait object in `ProjectEnv`: breaks its derives and test equality |
| D641 | `git::read_at` = `open` + `locate` (ref, commit, tree walk, entry mode, object presence and size; no blob read) + `blob`; V §5.3's `read_at(dir, ref, path)` kept as their composition | the phase must know "not found / unusable" while routing (to try the next source) but take a request slot before reading bytes (D504, D653) | reading the blob while routing: reads past the limit |
| D642 | `gix` only in `git/read_at.rs`, behind pin-core feature `local`; its API names no `gix` type (ids as 40-hex `String`); isolated open of exactly the directory (no env, no system/global config, no includes) | R13; a shell-out backend replaces one file (§L L1); isolation is what makes a hostile `.git/config` inert | `gix::open` defaults (reads env and global config); `gix` types in `follow.rs` (couples the phase to the backend) |
| D643 | Unusable = `extensions.refStorage` ≠ `files` (reftable), `extensions.objectFormat = sha256`, a missing object (`lacks an object (partial clone)` when a promisor is configured, else `lacks an object`), or another open error (`cannot be opened`); detected by our capped parse of the config before `gix` opens | VD50; the evaluation: `gix` misses reftable refs silently; `read_capped` is the existing bounded reader | trusting `gix`'s errors (silent miss); one text for every missing object (misnames a shallow clone) |
| D644 | Ref order VD50 exactly; a ref is a validated name component (no `..`, no leading `-` or `/`, no control byte, ≤ 255 bytes) or a 40-hex SHA; no ref → `refs/remotes/origin/HEAD`, symbolic refs ≤ 5 hops; tags peeled to a commit | VD50; ref text comes from repository and followed files | revspecs (`gix` `revision`, +0.7 MB; VD50 says none) |
| D645 | `locate` walks trees itself: ≤ 64 components, no `.`/`..`/empty, one leading `/` dropped; each tree ≤ 8 MiB and the blob ≤ 1 MiB by header before decoding; only regular blobs; a missing or non-regular entry is `has no file <file> at <ref>` (next source); an oversized blob or non-UTF-8 text is `could not be read (too large)` or `could not be read (not UTF-8)` (no other source) | bounds decoding of hostile objects; a symlink or submodule is not the file GitLab includes; size and encoding fail as the API path does (VD54) | `lookup_entry_by_path` (decodes trees without a cap); falling back to the API after `too large` (the API's cap is the same) |
| D646 | `<local>` and note texts as §F.6 (exact) | V §6.1 L2's list plus the two cases it does not name (missing file, open error) | — |
| D647 | Candidates: (2) every run project with a `.git` entry, by its origin (read for matching only); (3) direct children of each `ProjectEnv.group_dirs` folder, directories by `symlink_metadata` (symlinks skipped), with a `.git` entry, ≤ 2 048 per folder in name order, scanned once per run; order Run (by root) then Group (innermost folder first, children by name) | VD39; D606/D609 (listed folders only); determinism (VD43); the cap bounds the per-child probes (`.git`, owner, origin), not the listing: `read_dir` lists every name for the name order (rev. 2, review L7) | scanning every chain folder (D609 forbids); following symlinks (a link in a trusted folder could point anywhere) |
| D648 | Owned = the directory entry, its `.git` and every git dir behind a `.git` file pass `config::git_trusted` (current user or root, D182 seam, links not followed). Not owned → accepted only as a direct child of a listed `trusted-groups` folder; else not read: an automatic candidate gives a `trust` warning, a `sources` path the `owned by another user` warning | D182's reasoning holds (no non-root user can plant a root-owned checkout; container checkouts are root's); D606/D609 define the trusted folders. Rev. 2 (review M6; main 2026-12-10: keep D182): pinned by `owned_root_accepted` (T11); T39 amends VD49 and V §6.1's text; owner question with main (§L L3) | VD49's literal uid = euid (refuses root-owned container checkouts; §L L3); "anywhere inside a listed folder" (an archive below a listed folder, D606) |
| D649 | A `sources` local path is absolute, `~/…` (the canonical `$HOME`, as `trusted-groups`), or relative to the folder of the file that sets it (V §9); rev. 2: that folder is the lexical parent of the path the loader opened (absolute, `~` expanded, **not canonicalised**), the join is normalised lexically, and only the result is canonicalised at qualification (T14); `config show` keeps the written value (D485) | V §9 "relative to the directory of the config file"; `~/` as the global file's other paths; a Home-Manager-linked global file (D255) canonicalises into `/nix/store`, where a relative path finds nothing (review M5; main 2026-12-10) | relative to the cwd (changes with where the user runs); the canonical folder (rev. 1; breaks linked config files) |
| D650 | A `sources` path qualifies when it is a checkout (a `.git` entry) whose origin path equals the key (case-insensitive; any host) and D648 holds; else the warning `sources entry <K> (<layer> config): not a checkout of <K>` (class `follow`) or `…: owned by another user` (class `trust`), once per run, only when a want routes to the entry; then the next source | VD48, §6.1, R8.3-1 (the directory never printed); warnings only for entries in use | warning at load for every entry (noise for unused mappings) |
| D651 | Route order (1) `sources` entry → (2) run repositories → (3) group children → (4) API; a used URL entry wins over local copies, a passed-over one falls through to them (S64); a local hit never reaches the API; `LocalCopies` sits beside V1e-1b's slot-pair `Sources`, and `Source::Local { path }` is unchanged (its verdict is `LocalCopies::entry`) | VD39 rev. 3/6; keeps the public `Source` type and its doc test; a repository-slot local path cannot exist (S27, D593) | a `copy` field in `Source::Local` (breaks the public type) |
| D652 | A local read is the address (origin `host_key`, origin path, the want's ref, file): `insert_as(key, scope, read_as = that address)`, so nested wants go to the origin host (VD59 rev. 5, row 74); one followed file per address across routes (D478); `Via::Local` reads a nested same-source want (same host, project, ref) from the same copy | row 74 without the plugin knowing local copies; V §6.1 "fetched the same way" | keeping the written key as `external` (the include's host would be the file host: rev. 4's hole) |
| D653 | A local read takes a slot of the pass's one slot set (≤ 150 for all routes); repositories opened once per canonical directory per run; `locate` and blob reads memoised per run | VD45 "at most 150 external files per pass"; VD43 one read per run | local reads unbounded (a hostile config could make thousands of reads; §L L5) |
| D654 | `<local>` = `no local copy` when no candidate of (1)–(3) was tried, else the first miss in source order (§F.6; over alternatives, alternative order first, D660; a foreign `sources` checkout is tried, D666); `<dir>` = the candidate's `shown` (relative to the cwd, escaped, clipped to `TEXT_MAX`); for a `sources` path `<dir>` is `of sources entry <K> (<layer> config)`; it goes into the row, JSON reason and note (S42); a read's `no local copy; …` tail is rewritten with the want's `<local>` | V §6.1 L2; R8.3-1 forbids the directory of a `sources` path in any note; escape: folder names in a trusted folder are not the user's text | printing the `sources` path (VD74/R8.3-1); the last miss (the first is the user's mapping) |
| D655 | A local read's `verbose` note: `include <label> is read from the local copy <dir> at <refname> (<commit>)`, for a `sources` path `… from sources entry <K> (<layer> config) at …`; full 40-hex commit; once per (label, text). Rev. 2 (checkpoint 1, L1): only for an include of a run file | VD40 ("names directory, ref and commit"); R8.3-1; a nested label is text of a followed file that no request carried (VD62), which is why D563 gives nested includes no note | an abbreviated SHA (ambiguous); a note for nested includes (rev. 1: with `-v` a file name written in a followed file was printed) |
| D656 | Text read from a local copy is followed text (VD47): guarded and reported as V1e-1a/1b (by file id); never written; the checkout's working tree, index and refs are never touched | VD47, VD57; V §10 bytes property | — |
| D657 | `deny.toml` allows `Zlib`; DENY (`bans licenses sources`, offline) and STATIC run in T3 (fail fast: the musl build compiles) and T37 (the binary runs; the size delta is measured only here, review L6) | R13; V §10 coverage gap | STATIC only at the end (a musl failure after 30 tasks); a size delta at T3 (LTO strips the unused `gix`) |
| D658 | D480 is superseded: `LOCAL_LATER` removed; every test asserting it changes in T17 (D661) | the carry-over (main spec l.2351) | keeping the note for unqualified paths (the S32 warning replaces it) |
| D659 | Test repositories are built in process by `pin_core::test_support::repo` (`gix`, feature `test-support`), never by a `git` binary | V §10 ("built in temp dirs with `gix`"); the Nix checks have no `git` | committed `.git` folders (git cannot track them) |
| D660 | A want's alternatives (a component's two template paths) go through the local sources (1)–(3) first, all of them in alternative order (`Pass::Local`; a local miss on a non-last alternative advances without a slot or request), then through the API (4) in alternative order with the 404 rule unchanged (`Pass::Api`); `<local>` = the want's first miss in (alternative, source) order, i.e. alternative 0's | VD39 "local before network"; today only an `HTTP 404` advances (`run/pass/follow.rs:178-184`), so a local miss of `templates/N.yml` would end the want or spend a slot on a 404 before the local hit of `templates/N/template.yml` (review H1) | per alternative local-then-API (the API 404 precedes the local hit); `<local>` of the last alternative (inconsistent with D654's first-miss rule) |
| D661 | Every existing test asserting `LOCAL_LATER` (`route_local_passed_over`, `vd74_notes_name_entry_only`, `global_local_path_noted_not_read`, `group_sources_entries`, `guard_sources_note_no_followed_spelling`, 1c's `local_reason_is_no_local_copy`) changes in T17, the commit that removes it; T0's grep confirms the list; every serial F task runs `TT ''` | no commit with a red toolkit test; the Invariants' "only named changes" holds at every GATE (review H2) | rev. 1's split T17/T21 (T17–T20 red, unseen by `TC route_`); build-up markers (hide the red instead of fixing it) |
| D662 | An unusable copy (`Unusable(*)`) also gives the `verbose` note `<miss>; it is passed over` (e.g. `local copy lib uses reftable; it is passed over`), once per text, whatever later source serves the want | V §5.3 ("unusable … next source and a `verbose` note"), S42 (review M1) | the reason only (silent when the API serves the want); a note for every miss (noise: a missing ref is normal) |
| D663 | Hostile git files: every fixed git file (`HEAD`, `config`, `packed-refs`, `objects/info/alternates`; `.git` file and `commondir` via `git_dirs`) and every candidate loose ref is lstat-checked by `git_file_ok` (absent, or a regular file ≤ `GIT_FILE_CAP`) before `gix` reads it, else `Unusable(Open)`; tag and commit headers ≤ `HEADER_CAP` (1 MiB), peeling ≤ `PEEL_DEPTH` (5); `gitoxide.objects.allocLimit` as D696. Residual (§K R9): a file swapped after its check | `gix` reads these with plain blocking reads and "does not impose an overall memory limit, regardless of trust level" (`open::Options::with_enforced_trust`); a tarball in a listed folder or the run folder plants a FIFO ref (hang) or `packed-refs -> /dev/zero` (OOM) (review M3) | trusting `gix`'s reads (hang/OOM); `O_NONBLOCK` opens inside `gix` (not exposed) |
| D664 | `gix` opens with `config_overrides(["core.useReplaceRefs=false", …])`; isolation is proven by `Repo::config_files()` (only `<git_dir>/config`) and the open permissions equal to `Options::isolated()`. Rev. 2 (security review 1, L2): every tag, commit, tree and blob is checked against its id after decoding, else `Unusable(Open)` | replace refs are on by default in `gix` and isolation blocks `GIT_NO_REPLACE_OBJECTS`, so `Located.commit` could name a commit whose content was not the one read; rev. 1's plants could not go red (`gix` ignores `refStorage`; no env-map API for a `$HOME` canary) (review M4). `gix` does not check ids, and another user can own the objects behind an alternate | the `$HOME` canary (cannot reach `gix` without the process env) |
| D665 | One resolver `git::git_dirs(root, trusted)` feeds `owned` (T11), `read_at::open` (T3) and the `extensions` parse (T7); `gix` opens exactly the resolved git dir; a `commondir` inside a `.git` directory is refused (`NoGitDirs::CommonDirInGitDir` → `Unusable(Open)`, not owned) | rev. 1 resolved git dirs three ways (`linked_git_dirs` returns `None` for a `.git` dir, `git.rs:170`; T7; `gix`), and `gix` follows a `commondir` in a `.git` dir that nothing checked; `open_path_as_is` on the worktree would open it as a git dir (review L4) | a new `Refused` variant (breaks exhaustive matches at `ignore_files.rs:290`, `own_path.rs:378`) |
| D666 | A foreign `sources` checkout (origin matches, D648 fails) is a tried copy: `<local>` = `local copy of sources entry <K> (<layer> config) is owned by another user`, as for automatic candidates; a not-a-checkout entry is no copy (`<local>` stays `no local copy`) | V §6.1 L2 lists `is owned by another user`; rev. 1's F.3 set `first_miss` for a foreign candidate but not for a foreign entry (review L3) | `no local copy` for a foreign entry (hides why the user's own mapping was not read) |
| D667 | What `gix` reads before we can check its result is checked first, by its own rules: `config.worktree` and a worktree's `gitdir` as D663's files; the whole alternates chain, walked with `gix`'s parser (≤ 5 deep, ≤ 32 in all, else `Unusable(Open)`); `commondir` is trimmed at its end only, and the common dir `gix` opened must be the one `git_dirs` resolved | all three seen in T3 and G1: a FIFO as one of these files hangs `open`; with a leading blank in `commondir`, `owned` (D665) judged one folder and `gix` opened another | refuse any alternates (breaks `git clone --shared` checkouts); a parser of our own (a second differential) |
| D668 | `packed-refs` has a cap of its own, 16 MiB (`PACKED_REFS_CAP`), still only as a regular file; every other git file keeps D663's `GIT_FILE_CAP` | 1 MiB is about 18 000 tags: a real, large repository was passed over as `cannot be opened` (leg G2); with the cap planted away, the test that opens 300 000 refs (17 MiB) took under 1 s in a debug build | one larger cap for every git file (no other grows with the repository); no cap (`gix` reads the file whole) |
| D669 | The ref and the file in `<local>` are escaped (`term::escape`) and clipped (`TEXT_MAX`) each, as `<dir>` is. `<local>` is printed only behind `include <label>`; the D650, D648 and D662 texts, which stand alone, name neither. A nested want still gets no note for its reason (D563) | for a nested want both are text of a followed file (VD62); its VD42 label already names project, ref and file, so `<local>` adds no text, but a reason must not carry a control character or an unbounded ref | a text without them for nested wants (a form outside §F.6; the label names them anyway); escaping only in the sinks (JSON and the stored record would hold the raw text, `<dir>` not) |
| D695 | The pass's files say whether the include limit was reached (`ProjectFiles::limit_reached`), and an include without a record then reads `could not be read (include limit 150 reached)` whatever the switches; amends D483, whose row-82 text for both switches off stays when the limit was not reached | local reads take slots (D653) and need no switch, so a default run can reach the limit; seen in a whole run: `is not read (no local copy; api-includes = false)` for a file that the copy has. The per-file cap (D546) counts as the limit, as in the warning | a record per include past the limit when both switches are off (undoes D546's bound); dropping row 82's text for an unrecorded want (a model built without the phase needs it, `unrecorded_both_off_is_not_read_off`) |
| D696 | `gix` may decode an object in at most 64 MiB (`DECODE_CAP` = `allocLimit`; `TREE_CAP`, `HEADER_CAP` and `BLOB_CAP` still bound the object itself, by its header). A lookup pays the budget of D697 for what `gix` does: 4 KiB for each look at an object and for each delta below it, then the whole buffer, or 64 MiB when decoding fails. A chain of more than 4 095 deltas is `Unusable(Open)` | the buffer holds the largest object of the delta chain twice, and the deltas: with 8 MiB a file of 600 KB next to one of 5.3 MB in a pack could not be read (security review 1, L3). A higher limit alone would let a small folder with a large base cost 64 MiB of work while the budget counts its size. `git` writes no longer chain | going on to the next source when `blob` fails (D645: a located file ends the route); counting the object's size only |
| D697 | One budget per run for finding files: 1 GiB decoded (`LOOKUP_CAP`), over all copies. The object that does not fit, and every lookup after it, is `Unusable(Spent)`: `<local>` = `local copy <dir> is not searched (limit of 1 GiB of git folders per run reached)` (D700 adds the time to the text), then the next source. A count, not a time, so equal runs give equal results; spent, it was some 3 to 5 s, id checks included (D664) | only the 150 reads were bounded, not the misses: 60 nested wide folders and many missing names took 0.85 s per include, hours in all (security review 1, M2); a plain fetch of an included project brings them | a cache of folders (other folders per include avoid it); a time limit (results would differ between runs) |
| D698 | An include's address is limited: host, project and ref 255 bytes each, a file path, a component reference and a URL 1 024. Over it nothing is read, for the reason `its address is too long`, and the label is cut to `NAME_MAX`; run files, too, their own `local:` included. Every note and warning cuts a label to `TEXT_MAX`; the whole one decides what is a repetition | a YAML alias repeats a text of 500 KB for 3 bytes: one followed file took 528 MB, and each line printed the whole name (security review 1, M3). 255 is the limit of `is_ref_name` and of a project path on GitLab | 4 096 for a file (the review's example: four times the memory, and no real path needs it); a limit on the sum only (one long name would push out the others) |
| D699 | Packs are found by their own `.idx` only (`core.multiPackIndex=false`) | `gix` takes an `.idx` only next to a regular `.pack`, but opens each pack that a multi-pack index names without a look at it, also outside the folder (`../`): a FIFO there blocked a default run (security review 1, L1). `git` keeps the `.idx` of every pack | a check of `pack/*.pack` (misses names with `../`); reading the index ourselves |
| D700 | Behind the count of D697, a time limit: 60 s per run (`WORK_TIME`) for finding and reading files in local copies together, not the run's wall time, looked at before each object. Past it, lookups are `Unusable(Spent)`, and the text of D697 names both limits: `… is not searched (limit of 1 GiB or 60 s for git folders per run reached)`; a file found but not read is `could not be read (limit of 60 s for git folders per run reached)`, and no other source is asked (D645). Amends D697 | a compressed object may hold any number of empty blocks: a folder with 5 MB of them, which `git push`, `gc` and `clone` carry, cost 0.44 s and 16 KB of the count per lookup, up to 2.5 h in a run (extrapolated; security review 2, F1). `gix` tells the stored size of the last object only, not of its delta bases, so no count sees it. The count takes 3 to 5 s, so only a repository far off its rate reaches the time: other runs give equal results | the time limit alone (equal runs would differ near it); counting stored bytes (misses the bases); a cache of folders (many small deltas on one padded base avoid it) |
| D701 | An include entry is built, with its copies of the address, only when it is asked for, so the model builds no more than it walks (150). Of a followed file the phase gets the first 152 wants in the order written: the 151 it decides (D546) and one that tells that there are more; entries that stand for no read do not count. When a followed file has more than 151, the limit warning says `at least <n> include(s) not read`. Run files: all. Amends D546's exact count | D698 bounds an address, not the number of them: 90 000 aliases of one name in 265 KB took 336 MB per file, 2.4 GB for eight files of a round (security review 2, F2), and the model as much for eight that include each other. Known: when the 152nd want repeats a decided one and nothing else is past the limit, there is no warning about the rest; the model then says that the limit is reached | counting the rest without building it (exact, but a second walk that must agree with the first in every form of an entry) |
| D702 | A repository remembers the objects that could not be decoded or have another id: they are `Unusable(Open)` without another attempt or charge. Amends D696 | each lookup below one damaged folder paid 64 MiB: 16 includes of one damaged checkout ended the search in all healthy ones, and the reason named those (security review 2, F3). Left: 16 different damaged folders do the same | not charging a failed decoding (it can cost as much as a good one) |
| D703 | The model of a followed file keeps a text or a name once, not once per list entry, job or read. `trigger: include:` and `extends:` lists, `inherit:` lists and the walks over them borrow; failed `!reference`s keep the number of a path; replaced values share the name of their job; a base's or a variable's name in a reason that is kept per job, use or read is cut to `TEXT_MAX`, as it is printed. No new limit and no new message. A trigger job pays units for each path it reads (one, and one per 24 bytes, D706) and for a forwarded name by its length; each child is kept once; the uses of one job stop at the budget | a YAML alias repeats a text for 3 bytes: 20 000 entries of 500 KB in a file of 558 KB took 10 GB, 90 000 ended the process under a limit of 12 GB (security review 3, N1). Left: copies that units pay for, 24 to 71 bytes each, end at the budget, but at up to 1.4 GB per model (1 GB since D706, R9) | a limit on the length of a path or a base (needs a message, and the copies per job stay) |
| D704 | Where the variable names in a text are is found once per scalar, for definitions and for texts over 256 bytes. The entry is keyed by the scalar's address, keeps the scalar alive, and holds only names and places in its text, each name once, shared by every read of it and paid for by its length, as a key (security review 4, P1: 16 bytes per name were kept for nothing; `$a` repeated in 1 MB under 240 nested anchors took 2.3 GB), so it depends on nothing else: which definition a name reads (the scope), and whether the scalar is a read at its position, are decided at every visit, and every visit still costs a step. Amends B3 (keyed by definition) | each alias, job or variable that shares a text split it again: the file of 763 KB of D703 took 299 s, now 1.6 s | the reads of a scalar per position, as maps and lists have (they depend on more than the text); only for aliases (`extends` and `!reference` share texts, too) |
| D705 | Of each YAML node a model keeps at most two values: the one where it is written and the one its aliases read. A node with an anchor of its own, inside a node that is built for an alias, is that anchor's shared value. An anchor inside itself is opaque, as GitLab refuses it | each of the up to 240 anchors nested around a text copied it for a flat 20 units: 145 files with 85 nested anchors each ended the process under 12 GB (security review 4, P2) | charge the copies by length (honest nested anchors would pay for copies nobody needs) |
| D706 | What a scope keeps per variable is shared or paid for by its length: the names of `rules:variables`, `matrix` and forwarded variables; a reason why a value cannot be read, which is cut to `TEXT_MAX` when it is kept, not when it is printed, and shared by the scopes that copy it; the job name in a definition. A unit of copied text stands for 24 bytes, as for a key, not 64 | 2 000 jobs that share a map of variables with a failed `!reference` copied the followed file's label (up to 1.5 KB) per variable and job: 10 GB from 478 KB; long texts alone kept 1.4 GB at the default | keep the reasons whole and pay for them (they are cut when printed) |
| D707 | A use pays for all it keeps: 80 units (D638 of V1e-1d; 64 before the merge), 2 per part (10 more past the eighth, D638), one per definition, and its texts by length: context, cut reason, written value, parts | uses are repeated by aliases and `extends`: 3 000 jobs that share 2 000 `services:` in 54 KB ended the process under 12 GB; a value of 4 900 variables, aliased 1 000 times in 12 KB, took 5.1 GB. Honest cost: about 75 units more per use with one image (about 90 with 80); with D706 12 % of what 2 000 realistic jobs need (merged 15 %), 7 % of 12 000 jobs with `extends` (13.5 M of 19.5 M; merged 9 %, 13.7 M) | 24 units (one model within 55 bytes per unit, but two took 1.3 GB, not D387's 500 MB) |
| D708 | The charts that one script names share its text and the `--version` of their command | a script of 200 KB with 5 000 charts took 1.8 GB, a version of 200 KB 3.7 GB | cut the texts (the edit needs them) |
| D709 | The scalars below one top-level key share its name (as D632 of V1e-1d); the line index of a file lives only while its references are read | 400 KB of key per scalar; 16 bytes per line and file: 336 MB for 20 files | — |
| D710 | All of a file's tree is paid for when the file is loaded: also the documents GitLab does not read (20 units per node, as the configuration's) and a tag's arguments (at least 4 units each). Merged with V1e-1d: the trees are dropped after loading (D629), so the other documents pay as their values are built, once per file (D630), and have no charge of their own | the loader keeps every tree of the run; these cost nothing until a use of the file was looked for: 145 files of 278 KB took 4.9 GB, 9 GB calculated for the largest. Honest cost: a `spec:` header's nodes, some hundred units per component file | drop the trees after loading (V1e-1d's D629 does; a rebase takes that and the charge of its `file_value`) |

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
   config file's folder as you name it (a linked config file's own folder, not the link target's).
7. A `component:` include tries both template paths (`templates/<name>.yml`, `templates/<name>/template.yml`) in
   every local checkout before it asks GitLab.
8. A checkout that is unusable (reftable, SHA-256, missing object) gets a `-v` note `local copy <dir> uses reftable;
   it is passed over` also when GitLab then serves the include.

### §E Scenario coverage

| Scenario/row | Check (task) | Planted violation → red | Seen |
|---|---|---|---|
| S21 | `s21_group_follow`, `s21_with_api_includes_still_local` (T22) | API before run repositories | [x] |
| S31 (H2) | `locate_ref_order` (T5), `read_at_ignores_working_tree` (T8), `s31_local_at_ref` (T26, the sibling form, review M2) | read the working tree / `HEAD` | [x] |
| D593 group-file local path read | `group_sources_entries` (T17, not a checkout), `d593_group_sources_path_read` (T26b) | resolve a group entry against the cwd (red in T26b only: `group_sources_entries` has an absolute path; until then `sources_base_*`, T10, pin the base) | [x] |
| S32 (H1 b) | `sources_path_wrong_origin` (T14), `route_local_entry_not_checkout_warns` (T17), `s32_wrong_origin_not_read` (T29) | skip the origin check | [x] |
| S33 (M1) | `group_children_*` (T13), `s33_sibling_from_group_folder` (T35) | siblings only among run repositories | [x] |
| S41 | `owned_*` (T11), `route_foreign_candidate_warns_next` (T18), `s41_foreign_outside_not_read` (T30) | accept a foreign checkout outside listed folders | [x] |
| S42 + default (D511) | `unusable_*` (T7), `local_reason_*` (T19), `s42_default_names_copy` (T27) | `no local copy` for an unusable copy; skip the `refStorage` check | [x] |
| S42 `--api-includes` note (V §5.3, D662) | `local_unusable_noted` (T19), `s42_api_variant_notes_copy` (T27) | drop the passed-over note | [x] |
| Components local first (VD39, D660) | `phase_component_*` (T20b), `component_second_template_local` (T28b) | a local miss ends the want | [x] |
| S43 (local) | `s43_local_too_large`, `local_blob_over_cap_no_fallback` (T28) | skip `external_ok` for local reads | [x] |
| S53, row 74 (r4 M1 b) | `phase_local_file_host_is_origin_host` (T20), `s53_nested_to_origin_host`, `s53_nested_to_origin_host_evil_enabled` (T32) | the include's host as the local file's host | [x] |
| S64 | `route_url_used_wins_over_copies`, `route_url_off_then_copies` (T17), `s64_default_reads_sibling` (T31) | URL used with `api-sources` off | [x] |
| Bytes unchanged (V §10) | `phase_local_bytes_unchanged` (T20), `local_checkouts_bytes_unchanged` (T23) | write to a checkout's working tree; write to its `.git/index` (`in_run` writes nothing, T23) | [x] |
| VD43 order, P5 | `local_group_order_independent`, `p5_group_folder_equals_inside_app` (T23) | — (properties; S33's plant covers P5) | [x] |
| Default no request (VD66, S63) | `local_default_no_request` (T23) | route reads the API with `api-includes` off | [x] |
| D606/D609 listed folders | `group_children_unlisted_folder_never_scanned` (T13), `only_listed_folders_children` (T36) | scan every chain folder | [x] |
| D653 slots | `phase_local_takes_slot` (T20) | local read without a slot | [x] |
| D654 `<local>` | `local_reason_first_miss`, `local_reason_closed_set`, `local_reason_sources_foreign` (T19) | the last miss | [x] |
| D648 root, D649 base | `owned_root_accepted` (T11), `sources_base_symlinked_global_file` (T10) | canonicalise the base (T10); root → foreign (T11) | [x] |
| D663–D665 hostile git files | `git_file_ok_forms`, `hostile_commondir_in_git_dir` (T1c), `open_isolated_config_files_only`, `open_permissions_isolated` (T3), `hostile_fifo_ref_no_hang` (T5), `hostile_huge_commit_header` (T6), `hostile_dev_zero_packed_refs` (T7), `replace_refs_ignored` (T9) | drop each guard / override; `Options::default()` | [x] |
| VD47/VD62 sinks, R8.3-1 | `guard_local_markers_every_sink`, `local_dir_escaped_every_sink`, `sources_path_dir_never_printed` (T33) | locally read files as run files | [x] |

### §F Snippets

**F.1 `git::read_at`** (`crates/pin-core/src/git/read_at.rs`; types always compiled, functions under `feature = "local"`):
```rust
pub const BLOB_CAP: u64 = 1 << 20;      // = the Files API cap (VD54 `too large`)
pub const TREE_CAP: u64 = 8 << 20;
pub const MAX_COMPONENTS: usize = 64;
pub const SYMREF_DEPTH: usize = 5;
pub const HEADER_CAP: u64 = 1 << 20;    // tag and commit objects (D663)
pub const PEEL_DEPTH: usize = 5;         // tag objects peeled (D663)

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located { pub refname: String, pub commit: String /* 40-hex */, pub blob: String /* 40-hex */, pub size: u64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Miss { NoCheckout, NoRef, NoFile }          // NotRegular folds into NoFile (D645)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable { Reftable, Sha256, LacksObject { promisor: bool }, Open, Spent /* D697, D700 */ }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitReadError { NotFound(Miss), Unusable(Unusable), TooLarge, NotUtf8 }

pub struct Repo { /* gix::ThreadSafeRepository, git_dir, promisor */ }
pub fn extensions(config: &str) -> Option<Unusable>;                       // pure (T7)
pub fn open(dir: &Path) -> Result<Repo, GitReadError>;                     // git_dirs → exact git dir, isolated (T3, T7)
#[cfg(any(test, feature = "test-support"))]
impl Repo { pub fn config_files(&self) -> Vec<PathBuf>; }                 // D664 (T3)
pub fn locate(r: &Repo, git_ref: Option<&str>, path: &str) -> Result<Located, GitReadError>; // T5–T8
pub fn blob(r: &Repo, l: &Located) -> Result<Arc<str>, GitReadError>;     // ≤ BLOB_CAP, UTF-8 (T8)
pub fn read_at(dir: &Path, git_ref: Option<&str>, path: &str) -> Result<(String, Arc<str>), GitReadError>;
```
`open` algorithm (T3, T7): `git::git_dirs(dir, |_| true)` (`Missing` → `NoCheckout`, else error → `Unusable(Open)`) →
`git_file_ok` on `HEAD`, `config`, `packed-refs`, `objects/info/alternates` of git dir and common dir (→
`Unusable(Open)`) → `extensions(read_capped(config of common or git dir))` → `Unusable` → `gix` open of exactly
`git_dir`: `Options::isolated().open_path_as_is(true).config_overrides(["core.useReplaceRefs=false",
"core.multiPackIndex=false", "gitoxide.objects.allocLimit=67108864"])` (D664, D699, D696).
`locate` algorithm: candidate names for `Some(r)`:
`refs/tags/r`, `refs/remotes/origin/r`, `refs/heads/r` (each only if `r` validates), then `r` if `is_commit_sha(r)`;
for `None`: `refs/remotes/origin/HEAD` (follow ≤ `SYMREF_DEPTH`); each loose candidate passes `git_file_ok` first (D663);
first that exists → peel to commit (≤ `PEEL_DEPTH` tags; each tag/commit `find_header` ≤ `HEADER_CAP` before decoding,
else `Unusable(Open)`; a non-commit → `NoRef`; missing object → `LacksObject`); walk the path: per component `find_header(tree)` ≤ `TREE_CAP`, decode, find
the entry; last entry mode regular blob else `NoFile`; `find_header(blob)` (missing → `LacksObject`; > `BLOB_CAP` →
`TooLarge`).

**F.1b `git::git_dirs`** (`crates/pin-core/src/git.rs`, T1c; std only, no `gix`; D665):
```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitDirs { pub git_dir: PathBuf, pub common: Option<PathBuf> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoGitDirs { Missing, Refused(Refused), CommonDirInGitDir }
/// `.git` dir → { root/.git, None } (accepted by `trusted`; `root/.git/commondir` present → CommonDirInGitDir);
/// `.git` file → `linked_git_dirs(root, trusted)` (Ok(None) → Missing); no `.git` → Missing.
pub fn git_dirs(root: &Path, trusted: impl Fn(&Path) -> bool) -> Result<GitDirs, NoGitDirs>;
/// absent → Ok; `symlink_metadata` a regular file ≤ GIT_FILE_CAP → Ok; else Err(NotRegular | TooLarge) (D663).
pub(crate) fn git_file_ok(path: &Path) -> Result<(), Refused>;
```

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

**F.3 Route** (T17–T19; V1e-1b's URL arm unchanged; `Pass` D660):
```rust
pub(crate) enum Pass<'a> { Local, Api { local: &'a str } }
pub(crate) struct Routed {
    pub note: Option<String>,
    pub notes: Vec<String>,                              // D662 `<miss>; it is passed over` (Unusable only)
    pub warns: Vec<(WarnClass, String)>,                 // D650 entry warnings, D648 foreign warnings
    pub read: Option<Result<(Admitted, Via), NotRead>>,  // None: Pass::Local found nothing that decides
    pub first_miss: Option<String>,                      // the `<local>` candidate of this alternative
    pub used: Option<SourceEntry>,
    pub local: Option<(LocalCopy, Located)>,             // Some iff Via::Local
}
pub(crate) fn route(env: &ProjectEnv, loc: &dyn Locate, e: &External, in_followed_file: bool, pass: Pass) -> Routed {
    // Pass::Api { local } → (4) only: read = Some(admit_with(env, e, local).map(|a| (a, Via::Api)))
    // Pass::Local:
    // (1) entry: URL → V1e-1b (used → return; VD44 → return; passed → note, fall through)
    //     Local  → match env.local.entry(project): Some(Ok(c)) → try(c); Some(Err(NotCheckout)) | None → warn
    //              entry_not_checkout(entry), fall through; Some(Err(Foreign)) → warn(trust, entry_foreign(entry)),
    //              first_miss.get_or_insert(local_miss(LocalAt::Entry(entry), Foreign)) (D666), fall through
    // (2), (3): for c in env.local.candidates(host_key(host), project):
    //     c.foreign → warn(trust, foreign_copy(&c.shown)) once; first_miss.get_or_insert(local_miss(c, Foreign))
    //     else try(c)
    // try(c) = match loc.locate(c, git_ref, file) {
    //     Ok(l) => return Routed { read: Ok((Admitted::local(c, e), Via::Local)), local: Some((c, l)), .. },
    //     Err(TooLarge | NotUtf8) => return Routed { read: Err(Unreadable(TOO_LARGE | NOT_UTF8)), .. },
    //     Err(NotFound(m)) => first_miss.get_or_insert(local_miss(c, m)),
    //     Err(Unusable(u)) => { notes.push(passed_over(c, u)) /* D662 */; first_miss.get_or_insert(local_miss(c, u)) } }
    // end of Pass::Local: Routed { read: None, first_miss, .. }  (the phase decides: next alternative or Pass::Api)
}
impl Admitted { pub(crate) fn local(c: &LocalCopy, e: &External) -> Admitted } // host c.host, project c.project, e's ref, file
```

**F.4 Phase** (T17, T20, T20b, T21; changes only):
```text
want state: (w, stage, passed, pass: Local { first: Option<String> } | Api { local: String })   // T20b, D660
Pass::Local round: r = routed(.., Pass::Local); emit r.note, r.notes (note_follow_text_once), r.warns
  r.read = Some(x)               → x as today (slot, batch, 404 rule for a URL read)
  r.read = None, stage + 1 < n   → first = first.or(r.first_miss); push (w, stage + 1, passed, Local { first })   // no slot
  r.read = None, last            → push (w, 0, passed, Api { local: first.or(r.first_miss).unwrap_or(NO_LOCAL_COPY) })
Pass::Api round: r = routed(.., Pass::Api { local }) → as V1e-1b's admit (404 → stage + 1, still Api)
(T17–T20: the phase calls Local then, on None, Api on the same alternative — rev. 1's behaviour; T20b adds the loop.)
routed(env, ctx as &dyn Locate, f, via, copies, w, e, passed, pass):
  passed → as V1e-1b ((1) skipped); w.in_followed_file ∧ via[w.pos.0] == Local ∧ same_source(o.external, e)
         → loc.locate(copies[w.pos.0], e.ref, e.file): Ok → Via::Local read; Err → route(..)   // D652
  else route(env, ctx, e, w.in_followed_file, pass); emit r.note, r.notes, r.warns (ctx.warn_local_once(class, text))
slot: Ok((a, v)) as today (file_key(&a); one set for Api, Url, Local)                          // D653
batch read: match local { Some((c, l)) => ctx.local_file(&c, &l), None => ctx.gitlab_file(&a).await }
on Ok(t): insert_as(e, scope, a.external(), label, checked) ; via.insert(id, v); if Local: copies.insert(id, c);
          ctx.note_follow_once(label, read_local(..))                                           // D655
relocal(t, local) = t.strip_prefix("no local copy; ").map_or(t, |rest| format!("{local}; {rest}"))  // D654
```
As built (T20b), different from the sketch:
- **A `sources` URL that gets a 3xx (`passed`)** is not "as V1e-1b, (1) skipped, then `admit`": it is passed over as any
  other entry (D651; main, 2026-12-24): the want goes on with the local copies (`Pass::Moved` = `Pass::Local` without
  the entry), all alternatives first (D660), then the API; the `project moved` note stays and the entry is not asked
  again. An alternative that a 404 answered before the 3xx is not asked for again. A same-source read (D477) that gets a
  3xx used no entry and still ends there. Tests: `phase_url_moved_then_copies`, `phase_component_url_moved`,
  `phase_component_url_404_then_moved`.
- The local pass over the alternatives is one step (`next_read`), not one round per alternative, so slots stay in want
  order. The state is `Stand { stage, from, moved, api, miss }`; `copies` is the second half of `via`'s values.
- The probe past the limit (D577) follows the same steps over all alternatives and says nothing (no note or warning).
- (T21) `Err → route(..)` is for a miss or an unusable copy. A file that the includer's copy has but that is too large
  ends the route there, as in `route` (D645: no other source). `via` keeps the `sources` entry next to the copy, for the
  read note (D655). A miss in the same copy is not named: `route` looks there again, in source order, and its first miss
  is the `<local>`.

**F.5 Toolkit** (`crates/pin-toolkit/src/local.rs`, T11–T15):
```rust
pub(crate) const GROUP_SCAN_MAX: usize = 2048;
pub(crate) struct Candidate { root: PathBuf, origin: Option<(String, ProjectPath)>, owned: bool, shown: String }
pub(crate) struct RunCandidates(Vec<Candidate>);                       // once per run (T12)
pub(crate) struct GroupScan(RefCell<BTreeMap<PathBuf, Vec<Candidate>>>); // once per folder per run (T13)
pub(crate) fn owned(p: &Process, dir: &Path) -> bool;                  // dir + git::git_dirs(dir, git_trusted) (T11, D665)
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
/// `… is owned by another user`, `… cannot be opened`, `… is not searched (limit of 1 GiB or 60 s for git folders
/// per run reached)` (D697, D700); `<dir>` = `shown`, or `of sources entry <K> (<layer> config)`.
pub enum LocalAt<'a> { Copy(&'a LocalCopy), Entry(&'a SourceEntry) }   // Entry: a `sources` path (D654, D666)
pub fn local_miss(at: LocalAt, why: LocalWhy) -> String;
/// D700, a warning: `include <label> could not be read (<READS_SPENT>)`: found in a copy, no time left to read it.
pub const READS_SPENT: &str = "limit of 60 s for git folders per run reached";
/// D701: `include limit 150 reached: at least <n> include(s) not read, first <label>`.
pub fn limit_summary_cut(n: usize, first: &str) -> String;
/// D662 (verbose): `{local_miss}; it is passed over`, for `Unusable(*)` only.
pub fn passed_over(at: LocalAt, why: Unusable) -> String;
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

**F.7 Config** (T2, T10): `Layer.dir: Option<PathBuf>` (lexical parent of the opened path, never canonicalised, D649
rev. 2); `EffSources.bases: BTreeMap<String, PathBuf>`;
`value::local_dir(written: &str, base: &Path, home: Option<&Path>) -> PathBuf` (join + lexical normalisation, no I/O).
Example: global file `~/.config/pin-toolkit/config.toml` → `/nix/store/…-hm-config.toml` (a link), entry `"../ci-lib"`
→ `~/.config/ci-lib` (rev. 1: `/nix/store/ci-lib`).

### §G Test data

**G.1 Builder and scenes.** `pin_core::test_support::repo::Repo` (T4) builds every repository in process under
`$CARGO_MANIFEST_DIR/.tmp/<test>/`: commits with given files, tags (lightweight, annotated, tag-of-tag), branches,
`refs/remotes/origin/*` and `origin/HEAD`, packed refs, `[remote "origin"] url`, `extensions.*`, a promisor remote, a
removed object, a worktree `.git` file, an alternates file, an uncommitted working file, a replace ref, a raw object of
any size. T1c and T3 predate the builder: T1c uses plain scratch folders, T3 `gix::init` inside its tests. Scenes (toolkit tests): a
group folder `g/` with `app` (run files) and `lib` (`origin https://gitlab.example.com/teama/ci-lib.git`; `build.yml`
at `origin/HEAD` with `script: echo $TAG` at line 7), `trusted-groups = ["<g>"]` in a global file under a scratch
`$HOME` (`support::home_tree`), `git_ceiling` set (`support::run_group`); the owner seam
(`support::run_group_seamed`) for S41 and T34. Wiremock only for the API variants.

**G.1b Marker rule.** Followed texts in T33 carry `glpat-secret` in values, names and image hosts; `assert_no_marker`
on every run of T22–T23, T26–T36 that reads a followed file.

**G.2 Security checklist.**

| Invariant | Check | Plant | Seen |
|---|---|---|---|
| S1 a local read is git objects at a ref of a qualified checkout; never the working tree or index (VD57) | T8, T26 | read the working tree | [x] |
| S2 no repository config names a local path (S27 unchanged); a repository slot never holds a local copy | existing S27 tests, T15 | — (construction) | [x] |
| S3 ownership: directory, `.git`, linked git dirs (one resolver, D665) through the D182 seam (current user or root, pinned); foreign read only as a listed folder's child | T1c, T11, T18, T30 | check only `.git`; accept foreign outside; root → foreign | [x] |
| S4 symlinks: group children never followed; a `.git` link judged by its own owner; tree links refused; git files that are links refused (D663); a `sources` path canonicalised after a lexical join to its file's folder as opened (D649 rev. 2) | T1c, T8, T10, T11, T13, T34 | `metadata` in the scan; canonical base | [x] |
| S5 siblings only in listed folders (D606, D609), none in CI by default; there no foreign checkout either (T25a) | T13, T25a, T36 | scan every chain folder; pass `trusted-groups` as it is in CI | [x] |
| S6 origin check: path = project (and host = include host for (2), (3)) | T1b, T14, T18, T29 | skip the origin or host check | [x] |
| S7 file host of a local read = origin host (row 74) | T20, T32 | the include's host | [x] |
| S8 hostile repository: isolated open (only `<git_dir>/config` loaded, isolated permissions), nothing executed, includes not followed, replace refs ignored, ref names validated, symref and peel depth, size caps, alternates bounded, no `commondir` in a `.git` dir, objects checked against their ids | T1c, T3, T5, T6, T8, T9, T25e | `Options::default()`; replace refs on; ignore `commondir`; skip the id check | [x] |
| S9 bounds: ≤ 150 reads per pass over all routes; ≤ 2 048 child probes per folder; one open per directory; git files regular and ≤ 1 MiB before any read (no FIFO hang, no `/dev/zero`), packs by their own index only; tag/commit headers ≤ 1 MiB, trees ≤ 8 MiB, blobs ≤ 1 MiB before decoding; ≤ 64 MiB per decoding, ≤ 1 GiB of it per run to find files, ≤ 60 s per run to find and read them; addresses ≤ 255 and 1 024 bytes, ≤ 152 of them per followed file | T5, T6, T7, T13, T16, T20, T25b, T25c, T25d, T25f, T25g, T25h, T25i | local read without a slot; drop `git_file_ok`; drop the header cap; a budget per lookup; use the multi-pack index | [x] |
| S10 a `sources` path's directory in no output; `<dir>` escaped and clipped | T19, T33 | print the path | [x] |
| S11 locally read text guarded in every sink | T33 | locally read files as run files | [x] |
| S12 nothing written to a checkout | T20, T23 | write to a checkout's working tree; write to its `.git/index` | [x] |
| S13 a default run makes no request | T23 | API with the switch off | [x] |
| S14 a used URL entry wins over local copies; an unused one falls through (S64) | T17, T31 | URL with `api-sources` off | [x] |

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
  hit never API), T19 (`<local>` closed set), T20b (∀ alternative sets with a local hit at index i: no request;
  `phase_component_*`), T23 (no request by default; bytes unchanged; VD43; P5); expectations derive
  from the builder's commits and the request logs; literals only for user texts (§F.6).
- **Nix**: NIX at T3 and the joins (the `deny` check); STATIC at T3 (compiles) and T37 (the binary runs once).
- **Hang tests** (T5, T7): the call runs on a spawned thread joined with a 10 s timeout; a timeout fails the test, so a
  planted hang is red, not a stuck suite.
- **Live**: none new.

### §J Coverage gap (human runs)

- Real reftable (`git init --ref-format=reftable`) and partial-clone (`--filter=blob:none`) repositories made by `git`,
  once per `gix` upgrade (V §10).
- A real foreign-owned checkout (a second user, or a root-owned one under `sudo`) outside and inside a listed folder.
- The static binary (`result/bin/pin-toolkit`) run once against a real sibling checkout on a musl-only host (T3's STATIC
  only proves the musl build compiles; T37 runs `--version`).
- A default run over a real group folder with large repositories: that it stays far from both limits of a run, 1 GiB
  (D697) and 60 s (D700; also with a cold cache and on a slow or network disk) (`-v` names a copy that is not searched).
- That a GitLab server carries a pack with a padded object (security review 2, F1: seen with stock `git` only, `push` with
  `receive.fsckObjects`, `gc`, `clone`).
- A real group folder with many (> 2 048) entries: the note and the wall time.

### §K Risks

- R1 `gix` static/musl build fails — T3 runs STATIC first; stop and escalate (§L L1); D642 keeps the swap to one file.
- R2 `gix` API names differ from §F.1's sketch — §F.1 fixes behaviour, not calls; T3 records the version and the
  implementor maps the calls; the backend-neutral types keep the phase independent.
- R3 existing tests change because a run repository or group child now serves an include — T0's inventory; SNAP0's list.
- R4 TOCTOU between `owned` and `open` (a checkout swapped after the check), and between `git_file_ok` and `gix`'s read
  (a regular file replaced by a FIFO) — the same residual class as M-G's N3 (a); needs write access to the checkout or
  a listed folder; recorded for the security review and the README (D663). The checks run when a checkout is opened,
  and the follow phase opens it once per run (T16, D653), while `gix` reads `packed-refs` and the alternates again
  later: for these the window is the whole run, not one call. Loose refs are checked at each `locate`.
- R5 run repositories are as trusted as the run: an unpacked archive inside the run folder with a `.git` naming
  `teama/ci-lib` serves that project's includes — its text is followed text (guarded); documented (README Security).
- R6 V1e-1c rebase: 1c's `local_reason_is_no_local_copy` and texts in `follow.rs` — §N; T0 re-inventories; T17 owns
  the change (D661).
- R7 wall time of group scans in large folders — capped (D647), scanned once per run; §J.
- R8 disk: two targets at a time; STATIC in `/nix/store`.
- R9 memory: `gix` has no overall memory limit, but `allocLimit` bounds the whole buffer an object is decoded in, delta
  bases included, and it ends circular delta chains; D663's caps bound the objects, D696 the buffer (64 MiB). Residual:
  time, and no local write access is needed for it: a folder object with 5 MB of empty blocks comes with a plain
  `git clone` and cost 0.44 s per lookup (security review 2, F1), and git's default depth of 50 deltas over 31 MiB 0.38 s
  per read. D700 ends both after 60 s per run. What is left is the one object under way then, which `gix` does not
  interrupt: about 0.1 s for each MB of its pack that belongs to it (extrapolated), or, only in a planted pack (local write
  access or an unpacked archive), the 120 GiB that a chain of 4 095 deltas over a base of 30 MiB copies.
  The include lists of followed files: 152 entries of up to 3.7 KB each (D701), about 85 MB for the 150 files of a run at
  most (calculated), and as much for the wants decided.
  The model of a hostile followed file (D703–D710): what is kept per entry, alias, use, binding or file is shared or paid
  for; a unit stands for at most about 50 bytes on every shape measured, which is still more than D387 reckons with
  (500 MB for two models holds for the shapes of `tests/budget_memory.rs`). Peaks seen at the default: 0.97 GB for one
  model (merge keys with a name of 400 KB), 1.3 GB for a whole run (nine files of 278 KB with 95 000 `$` services each),
  1.1 GB for shared `variables:` whose values cannot be read. `limits.project-units` lowers all of them. Merged with V1e-1d, whose
  model is lighter: 0.77 GB for one model (about 40 bytes per unit), still 1.3 GB for a whole run.
  Time is not bounded by units where a long name is hashed or compared per entry (security review 4, P3; seen on a busy
  machine): about 1 minute for one file of 548 KB whose 100 jobs share an `inherit: {variables: [*f, …]}` of 50 000
  entries with a name of 400 KB; the budget ends it only at about 1 100 jobs, about 12 minutes per file (calculated).
  An `extends:` or a variable with a name of hundreds of KB, tens of thousands of times: 30 to 70 s per file, four files
  207 s. Many values replaced by a conditional include, times many jobs: 5 000 × 5 000 take 5 s, quadratic.
- R10 `gix` I/O blocks the current-thread runtime (`lib.rs:1094`) during routing and local reads; harmless while no
  request is in flight then; V1e-2b revisits (review N1).
- R11 V1e-1d also touches `run/pass/follow.rs`; ordering in outline §6 (review L8).
- R12 a FIFO planted as a loose object, a `.pack` or an `.idx` is not opened: `gix` takes regular files only, and no
  multi-pack index names others (D699; `hostile_fifo_pack`, `hostile_fifo_loose_object`). Residual: a file swapped after
  that look, as R4.

### §L Open for main (recommended defaults)

**Answered by main (2026-12-10):** every recommendation below is accepted, except where the plan review changed it
(L6: the base folder is no longer canonical, D649 rev. 2). Two items stay open for the **owner**; main asks the owner
itself: **L2** (the N1 widening, V1e-2b; recommended option B) and **L3** (the D648 ownership relaxation: root accepted,
the foreign exception only for direct children of listed folders). Until the owner answers, the plan builds D648 as
written; T39 amends the V spec text per the answer.
**Owner answered (2026-12-10, notes.md round 10):** L3 = D648 as written (current user or root); L2 = option B in
V1e-2b.

- L1 (`gix` vs shell-out) The owner already chose `gix` (Q2, notes l.38, VD40; R13 accepted: +121 crates, +860 KB, `Zlib`
  licence, reftable silent miss handled by D643, SHA-256 not supported (unusable, next source), musl untested). Shell-out:
  0 crates, +56 KB, but a `git` binary everywhere (breaks the static-binary promise), lazy fetch unless
  `GIT_NO_LAZY_FETCH=1` (git ≥ 2.44), env hygiene. **Recommended: no owner question; build with `gix`; T3 fails fast on
  DENY/STATIC and stops for the owner only then.**
- L2 (outline §7 Q2; **owner approved option B, 2026-12-10**) The N1 widening is V1e-2b's (owner decision), not 2a's. **Recommended: as
  the outline (option B in V1e-2b).**
- L3 (D648; **owner approved D182's rule, 2026-12-10**) Ownership = D182's predicate (current user **or root**) on the directory, `.git` and linked git dirs; the
  foreign exception only for **direct children of a listed** `trusted-groups` folder. VD49 says uid = euid and "inside a
  trusted-groups folder". **Recommended: D648** (root-owned container checkouts; D606/D609's trust boundary).
- L4 (D654, D655) For a `sources` path, `<dir>` and the read note name the entry (`local copy of sources entry
  teama/ci-lib (global config) has no v1`), never the directory (R8.3-1 over L2's `<dir>`). **Recommended.**
- L5 (D653) Local reads share the 150-read slot set with API reads (VD45 "external files"). **Recommended.**
- L6 (D649) `sources` local paths: absolute, `~/`, or relative to the setting file's folder. **Recommended.** Rev. 2
  (review M5, main): the folder as the file was opened, not canonicalised.
- L7 (D643, D645) Texts not in V §6.1 L2: `has no file <file> at <ref>`, `cannot be opened`, `lacks an object` without
  `(partial clone)` when no promisor is configured. **Recommended.**
- L8 Overflow block D660–D669 for review fixes. **Recommended: confirm.** The plan review used D660–D666; D667–D669
  remain for T24/T25/T40.

### §M Suggested batches

| Batch | Tasks | Agent |
|---|---|---|
| Lane 0 | T0–T3 (incl. T1b, T1c) | sonnet high (T3: opus high — STATIC/DENY gate) |
| G1, G2 | T4–T6, T7–T9 | opus high |
| O1, O2 | T10–T12, T13–T15 | sonnet high |
| F1, F2, F3 | T16–T18, T19–T20b, T21 | opus high |
| serial | T22–T23 | sonnet high |
| reviews | T24 (review card), T25 (Opus) | — |
| A1, A2 | T26–T28b, T29–T31 | sonnet high |
| A3, A4 | T32–T34, T35–T36 | sonnet high (A3: guard, high) |
| close | T37–T39 | sonnet high; T40 Opus |

### §N Interaction with V1e-1c and V1e-2b

**V1e-1c** (merges first; BA is after it). Files both touch: pin-core `follow.rs` (1c's T30 plant at `not_allowed`
l.412; 2a's T19 changes its signature, keeping the `no local copy` form), `plugin.rs` (`ProjectEnv.unseen_include`,
D610, beside 2a's `local`), `run/pass/follow.rs` (1c's tab-retry charge D498 is in `yaml.rs`; low conflict); toolkit
tests: 1c's `tests/anyway_residuals.rs` `local_reason_is_no_local_copy` asserts the `LOCAL_LATER` note for `sources`
local entries — 2a's T17 owns its permitted change (D661; the clause **becomes** the D650 warning; the `no local copy`
clause stays true for corpora without local copies). T0 re-runs §A.3 at BA and corrects line numbers.

**V1e-1d** (not planned yet; yaml-tree drop, compact Value, multi-tag comment, D499) also touches
`run/pass/follow.rs`. Order (outline §6, review L8): 2a does not wait for 1d; whichever merges second rebases onto the
other at its T0 (recommended: 1d is planned from 2a's merge); the overlap is the phase's read/insert path, small.

**V1e-2b** (after 2a): reads `Located.refname` for branch-like detection (`refs/tags/…` or a SHA ⇒ not branch-like) and
`LocalCopy.host` as the check's file host; adds `check-upstream` beside `api-sources` in the settings files 2a does not
touch. No 2a file is reserved for it.

### §O Decisions taken alone (planner; main may overrule by number)

- Design: D640 (discovery in the toolkit), D641 (`locate`/`blob` split), D642 (feature `local`, isolated open), D643
  (own `extensions` parse), D644 (ref validation, symref depth), D645 (manual tree walk, caps), D647 (scan rules, 2 048
  cap, order), D650 (warn only when used), D651 (`LocalCopies` beside `Sources`), D652 (origin address as `read_as`,
  `Via::Local`), D656, D657 (STATIC in T3), D658, D659. Rev. 2 (plan review): D660–D666 (§P).
- Asked in §L although decided: D648 (L3), D654/D655 (L4), D653 (L5), D649 (L6), texts (L7), overflow (L8).
- Process: two targets at a time; lanes G ∥ O, then F serial (F's tests use real builder repositories, so F follows
  G); four test lanes in two waves; one new test file per lane; `tests/support/mod.rs` untouched.

### §P Plan review resolution

Review: `review-v1e2a-plan` (read-only), `.superpowers/sdd/2026-12-10-v1e2/plan-review.md`, at `ba97036e`, code
`4728b9ed`; verdict approve-with-fixes. Rev. 2 (planner `fix-v1e2a-plan`, 2026-12-10) applies every finding; main's
calls: M5 base = the config file's path as given; M6 keep D182 + pinning test + VD49 text at T39; §L accepted except
where the review changed it; owner items L2 (N1 widening) and L3 (D648) stay open, main asks the owner. Every finding
was checked against the code; none was rejected.

| Finding | Code evidence | Change | Decision |
|---|---|---|---|
| H1 a local miss of a component's first template ends the want | `include.rs:293-296` (two alternatives); `run/pass/follow.rs:178-184` (only `HTTP 404` advances), l.123, l.199 | `route` gains `Pass` (T17); new **T20b** (phase: all alternatives local first, then API in order; `<local>` = alternative 0's first miss; 3 phase tests, plant); new **T28b** (E2E component in A1); §B.1, §D 7, §E, §F.3, §F.4 | D660 |
| H2 removing `LOCAL_LATER` breaks five tests, two named, in T21 | `grep -rn 'not read in this version' crates`: `sources_config.rs:575`, `:942/957`, `group_config.rs:794/832`, `sources_guard.rs:596`, `follow.rs:333,848` | all six permitted changes (with new assertions) moved into **T17** (files, verify `TT ''`, check `! grep …`); T21 trimmed; every F task verifies `TT ''`; §A.2 lists them, §A.3 + T0 grep them; Invariants "T17 only" | D661 (D658 amended) |
| M1 no `verbose` note for an unusable copy when a later source serves | V §5.3, S42 | `Routed.notes`, `passed_over` text; T19 `local_unusable_noted`; T27 `s42_api_variant_notes_copy`; §D 8, §E | D662 |
| M2 S31 tested in a form contradicting the spec | V l.454 vs rev. 1 T26 | T26 = S31's sibling form (note names `lib`); new **T26b** `d593_group_sources_path_read`; `group_sources_entries` covers D593's not-a-checkout path in T17 | — |
| M3 hostile `.git` files read by `gix` unguarded (hang, OOM) | `git.rs:208` `read_capped` only for `config`; `gix` docs (no overall memory limit) | T1c `git_file_ok`; T5 loose-ref guard + `hostile_fifo_ref_no_hang`; T6 `HEADER_CAP`, `PEEL_DEPTH` + `hostile_huge_commit_header`; T7 fixed-file guard + `hostile_dev_zero_packed_refs`, `hostile_fifo_head`; T3 `allocLimit`; §K R4, R9, §J, README (T38), T25 scope | D663 |
| M4 isolation plant cannot go red; replace refs on | `gix` `open::Options` docs (replacements on by default; `GIT_NO_REPLACE_OBJECTS` → `core.useReplaceRefs=false`) | T3: `config_files()`, `open_isolated_config_files_only`, `open_permissions_isolated` (replace the `$HOME` canary), `core.useReplaceRefs=false`; T4 `replace`; T9 `replace_refs_ignored`, new plants | D664 |
| M5 canonical base breaks Home-Manager-linked global configs | D255 (main spec l.1632); `config/mod.rs:896` `global_path` | T2/T10: `Layer.dir` = lexical parent of the opened path; lexical normalisation; only T14 canonicalises; `sources_base_symlinked_global_file` + plant; §F.7 example, §D 6, README | D649 rev. 2 |
| M6 D648's root acceptance unpinned | `config/mod.rs:1672-1679` `Owner::Root`; V l.1533–1536 | T11 `owned_root_accepted`; T39 amends VD49 and V §6.1 "A local source qualifies" text; §L L3 owner (main asks) | D648 rev. 2 |
| L1 `ci_no_group_siblings` impossible | P PD44 | T36: `--global-config G`, no `group-config-in-ci` | — |
| L2 S53 plant cannot reach `evil` | V VD71 | T32: positive "exactly one request to `gitlab.example.com`"; variant `…_evil_enabled` (global `[hosts]`, `remote-reads = true`) | — |
| L3 foreign `sources` entry vs foreign candidate `<local>` | rev. 1 F.3 | foreign entry sets `first_miss` (`local copy of sources entry … is owned by another user`); T19 `local_reason_sources_foreign`; T30 asserts it | D666 |
| L4 git dirs resolved three ways; `commondir` in a `.git` dir | `git.rs:168-170` (`None` for a `.git` dir) | new **T1c** `git::git_dirs` feeding `owned` (T11), `open` (T3), `extensions` (T7); `gix` opens the resolved git dir; `hostile_commondir_in_git_dir`; T37 grep | D665 |
| L5 origin reads of foreign checkouts with an always-true trust closure | `config/mod.rs:1785` (T38 M2 doc) | stated in T12; listed among T39's deviations; T25 scope | — |
| L6 T3 size delta meaningless; DENY needs network | LTO; `cargo deny` advisories | size at T37 only (T0 records BA's); DENY = `bans licenses sources`; T37 runs the static binary | D657 amended |
| L7 "bounded I/O" overstated | — | D647 and T13 state the cap bounds per-child probes, not the listing | D647 amended |
| L8 "drops" vs "becomes"; 1d unordered | — | "becomes" (T17 item 6, §N); §N + outline §6 order 2a vs V1e-1d | — |
| N1 `gix` I/O blocks the async phase | `pin-toolkit/src/lib.rs:1094` (current-thread runtime) | noted in T16, §K R10; T39 carry-over to V1e-2b | — |
| N2 D645 deviation unlisted | V §5.3 `lookup_entry_by_path` | T39 lists D645 | — |

Task count: 42 → **46** (new T1c, T20b, T26b, T28b). Lanes: 0 = 6, G = 6, O = 6, A1 = 5, A2 = 3, A3 = 3, A4 = 2;
serial F = 7 on the base worktree (legs ≤ 3).
