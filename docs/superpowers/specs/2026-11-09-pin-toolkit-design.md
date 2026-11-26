# pin-toolkit — pin CI and Helm references to immutable ids

Status: approved by owner 2026-11-10; revised 2026-11-10 with four owner changes (O5–O8 in [§13](#13-owner-answers)):
no compatibility layer, parser-based YAML discovery (spike S2 done: adopt with caveats, §6.9), real use
(DF1) before Helm with a smaller config first, lazy feature-gated resolvers. M4b-1 merged (0e2047b); M4b-2 built (branch `m4b2`, D75–D77); M4b-3 built (branch `m4b3`, D80–D85: moved-tag guard, release dates, §6.10); K built (branch `k-config`,
plan `docs/plans/k-config-consolidation.md`, D100–D131: one keys registry, kebab-case keys, strict uniform parsing,
`config check`/`config schema`, README Settings reference and Security; §7.1 as built); M7 built (branch `m7`, D86–D98: `helm-oci`, C5; plan `docs/plans/m7-helm-oci.md`); M8a built (branch `m8a`, commits `M8a.T1`…`M8a.T23` and the review fix-ups, D132–D155; plan `docs/plans/m8a-helm-values.md`; §4 H2/H3, §6.9, §14.1 as built); M-D and M-P built (branch `mdp`, D156–D182; plan `docs/plans/m-dp-defaults-projects.md`; §6.3–§6.5, §7.1, §14.1 as built); M-C built (branch `mc`, D183–D214; plan `docs/plans/m-c-policy-trust.md`; §6.6, §7.1, §7.3, §12, §14.1 as built); M-O built (branch `mo`, D215–D242; plan `docs/plans/m-o-diagnostics.md`; §6.4, §6.5, §7.1, §12, §14.1 as built); M-R built (branch `mr`, D243–D279; plan `docs/plans/m-r-remote-reads.md`; §12, §14.1 as built); V1a built (branch `v1a`, D280–D293; plan `docs/plans/v1a-tree-origins.md`; §6.3, §6.9, §12, §14.1 as built); V1b built (branch `v1b`, D294–D318; plan `docs/plans/v1b-pipeline-merge.md`; §6.1, §6.2, §12, §14.1 as built); next: M-G.
Date: 2026-11-09. Supersedes the "Helm chart pinning — separate tool" note in
`2026-11-01-pin-ci-design.md`. That spec describes the `pin-ci` behaviour the restructure starts
from; pin-toolkit promises no compatibility with it (D33).
This document is self-contained. The research it is based on is not in git, so every fact that
matters is restated here, with external sources cited.

## 1. Intent and why

`pin-ci` (this repo) already pins GitLab CI references in place, byte-exact and idempotent:

- images and services: `repo:tag` → `repo:tag@sha256:<digest>`, on every docker-v2 registry
- components: `…@1.0.0` → `…@<sha40>  # 1.0.0`
- classic includes: `{project, ref}` → `ref: <sha40>  # <ref>`

Teams that pin CI also deploy with Helm. Helm has the same problem: chart versions are often
ranges, `values.yaml` images use mutable tags, and `helm upgrade oci://…` lines run inside CI
scripts. No existing tool covers both GitLab CI and Helm while also keeping the
human-readable version and editing bytes exactly. Prior art as of 2026-11-09:

| Tool | Gap |
|---|---|
| Renovate | A PR bot. It does not pin GitLab components or includes to a commit SHA. `helm-values` has `pinDigests: false` by default. Chart deps get versions only |
| ratchet | Its GitLab parser handles only job `image:`, and it re-marshals YAML (not byte-exact) |
| frizbee | Images and GitHub Actions only. It drops the tag from the ref (`repo@sha256 # tag`) |
| pinact | GitHub Actions only |

Sources: https://github.com/renovatebot/renovate, https://github.com/sethvargo/ratchet,
https://github.com/stacklok/frizbee, https://github.com/suzuki-shunsuke/pinact.
GitLab itself recommends pinning components to a commit SHA: https://docs.gitlab.com/ci/components/.

**pin-toolkit** turns this repo into one Rust workspace:

- a shared **core library** with resolvers, versioning, release age, byte-exact edits, the report and exit codes;
- **plugins split by file format**: `gitlab-ci` and `helm` now, `github-actions` later;
- one binary that runs every enabled plugin in **one pass**, with **one report** and **one exit code**.

`pin-ci` has never been used in the real world, so pin-toolkit replaces it outright: no legacy mode,
no frozen output (D33). What carries over is the product property: edits touch only the reference
bytes, and a second run makes no edits.

Each plugin also works as a standalone tool. The toolkit is open source on GitHub, its CI pushes
builds to Cachix, and a Home Manager module installs and configures it.

## 2. Goals, non-goals, anti-goals

**Goals**
- G1. Apply the pin rule (§3) to every target in §4 and report each reference: `pinned`, `ok`, `updated`, `skipped (reason)` or `unresolved (reason)`.
- G2. Keep pin-ci's capabilities (every kind, the pin rule, byte-exact idempotent edits) through the restructure. Output and CLI may change; every change shows up in a reviewed snapshot diff (§11). No compatibility layer (D33).
- G3. Run in one pass: one file read, one write per file, a resolver cache shared across plugins, one merged report, one exit code.
- G4. Each plugin works standalone (`pin-toolkit <plugin>`, `pin-<plugin>`) and as a Rust library.
- G5. Make extension easy: a new file format means a new plugin crate plus one registration line. A new artifact source means a new core resolver.
- G6. Distribute through a Nix flake (crane), Cachix, a Home Manager module, static release binaries and a GitLab-usable container image.

**Non-goals**
- PR or MR bots, scheduling, opening merge requests. This is a CLI that pins in place now.
- Dockerfile `FROM`, docker-compose, Kubernetes manifests, kustomize, Flux and Argo CD. Each is a possible future plugin.
- Writing `Chart.lock` or `helmfile.lock` (§4, H1/H5).
- Per-platform digests. We pin the manifest-list digest, as today.
- Runtime-loaded plugins (dylib/WASM) and third-party out-of-process plugins (§5.2).
- `unpin`, Windows binaries, publishing to crates.io (revisit after the API settles).
- Renovate interop beyond images. Renovate understands `repo:tag@sha256` images, but it does not extract `@<sha>  # ver` components or includes. For those, pin-toolkit `--update` (M4b-2) is the updater. Document this.

**Anti-goals** (each one is a failure)
- Re-serialising YAML. Edits are byte splices on the original text. Untouched bytes stay identical, and comments, anchors, quoting and indentation survive.
- Silently skipping anything, auth failures included. Every reference ends in a reported state. A host that demands credentials we lack is `unresolved` with a login hint and exit 1 (pin-ci M4a rule).
- Pinning to a mutable ref when an immutable one exists and the consumer accepts it. For example: never a branch name instead of a SHA, never a bare version where a digest is accepted.
- Writing secrets to files, logs or the Nix store. Sending a token to a host that only a repo config named (§7.3).
- Implicit version bumps. Only `--update` changes versions.
- Reordering, reformatting, or adding a second trailing comment to a line that already has one.

**Constraints**

| Constraint | Source | Consequence |
|---|---|---|
| Rust for anything beyond thin glue. Edition 2024, one cargo workspace, tokio without `spawn` | owner | only Nix/CI glue outside Rust; no scripts in the run path |
| Byte-exact, idempotent edits: byte splices on the original text, never parse-and-rewrite. Discovery may use a span-preserving parser (§6.9) | product property (hard invariant) | core `Splice`/`LineIndex`; a second run makes 0 edits; property tests (§11) |
| No compatibility layer: the tool has no real-world users. Kept as product semantics: partial writes, fail-loud auth, min-age default off, pin-only default | owner (2026-11-10) | no legacy mode; R1/R2 fixed in M5c; snapshot tests instead of byte-identical goldens |
| Resolvers are pin-core cargo features, each built lazily on first use; no extra crates | owner (2026-11-10) | `Ctx` is not a god object (§6.2) |
| GitLab-centric first, easy to extend later | owner | gitlab-ci milestones come before helm; github-actions is designed for, built last |
| Open source on GitHub; GitHub Actions builds releases and pushes to Cachix | owner | §8.3 |
| Installable and customisable via a Home Manager module: plugin enable = in the build, settings = runtime | owner | §8.2, O1 |
| Credentials only from env, docker/helm config files or a global host binding; never in repo files or the Nix store | pin-ci contract + §7.3 | `[hosts]` is global-only; holds from the first config layer (M5d) |
| Light dependencies: no Node, no runtime tools; static Linux binary | pin-ci contract | musl static build, container without extra tools |

## 3. The pin rule

Owner's words: *"always an immutable id (sha256 / commit sha) where possible; keep human-readable
tag/version inline (`foo:<tag>@sha256:...`) or as trailing comment; where only a version is
possible (e.g. Chart.yaml deps) pin exact version."*

Operational form, for a reference r in a file whose consumer is C (GitLab, Helm, helmfile, Actions):

1. If C accepts an immutable form of r, write it. Keep the human-readable version **inline** when the syntax allows it (`tag@sha256:…`, `oci://c:1.2.3@sha256:…`, `--version 1.2.3`). Otherwise put it in a **trailing comment** `␣␣# <original>`. Never put the comment inside a flow mapping or sequence: it goes after the closing bracket. Never put it after a trailing `\` line continuation.
2. Otherwise, if C only accepts a version, write the **exact version**. When the original was a range, keep it as a trailing comment (`version: 1.2.7  # ~1.2`).
3. Otherwise report `skipped (<reason>)`, or `unresolved (<reason>)` when resolution failed.

## 4. Targets

Resolvers: **OCI** = docker-v2/OCI registry (manifest digest, tag list, timestamps). **GL** =
GitLab API ref → commit. **IDX** = classic Helm repo `index.yaml`. **GH** = GitHub API ref → commit.

### gitlab-ci plugin (`.gitlab-ci.yml`, `**/*.gitlab-ci.yml`, `.gitlab/ci/**/*.yml`)

| # | Kind | Location | Resolver | Output (human-readable kept) | Impossible / skipped | Milestone |
|---|---|---|---|---|---|---|
| C1 | `image` | top-level, `default:` and job `image:` (string or `name:`) | OCI | `alpine:3.20@sha256:<d>` (inline tag). Tagless `alpine` → `alpine@sha256:<d>` | value that does not parse as an image ref (e.g. `$VAR`) → `skipped (unparseable reference)` | exists (M1–M4b-1) |
| C2 | `service` | `services:` items (string or `name:`) | OCI | same as C1 | same | exists. Reported as kind `service` since M5d (before: `image`) |
| C3 | `component` | top-level `component:` line | GL | `gitlab.com/g/p/name@<sha40>  # 1.0.0`; re-pinned from its version comment; `--update` bumps (M4b-2, D75) | catalog-managed (`~latest`, `1.0.x`, partial `1`/`1.0`) → skipped. Host ≠ configured host → skipped (as built, M5d: host ∉ {primary} ∪ `gitlab-hosts`). `$`-host → `skipped (templated host)` (G1, D73); literal host with `$` in path/name/version → `skipped (templated reference)`, no request (G1 review M1) | exists |
| C3b | `component` | `include:` items `- component: <host>/<path>@<ver>` (**GitLab's documented form**; discovered since G1) | GL | same as C3, literal hosts only; a `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` host → `skipped (templated host)`; the alias moves to variable resolution V1 (D73) | as C3 | done (G1) |
| C4 | `include` | `include:` `{project, ref[, file]}`, block or flow, any key order | GL | `ref: <sha40>  # v1.2.3`. Flow: `{ …, ref: <sha40> }  # main`; re-pinned from its version comment; `--update` bumps (M4b-2, D75) | bare `{project}` (default branch): no target. `$` ref → skipped. `local:`/`template:` have no external id | exists |
| C5 | `helm-oci` | `script`/`before_script`/`after_script` items: `helm install\|upgrade\|template\|pull\|show … oci://h/p/c` | OCI (chart manifest) | `oci://h/p/c@sha256:<d> --version 1.2.3` or `oci://h/p/c:1.2.3@sha256:<d>`. A range `--version ~1.2` is skipped (`version range ~1.2`) until M8b `ver::semver` (D91). No comment needed: the version stays in `--version`/`:tag` | needs Helm ≥ 3.18 (≤ 3.17 ignores the digest of `:tag@sha256:` and pulls by tag; only `@sha256: --version` pins there, unchecked). A whole-word `$CHART` → no target (D86; the variable designs' not-resolved notes (VD68) cover it later); `oci://…$…` → `skipped (templated reference)`. `oci://c` with no version → `oci://c:<highest stable>@sha256:<d>`, the same way tagless images are handled (my call). `helm push`, `docker run … helm` → no target; a pull under a literal `helm push` destination of the same file → `skipped (pushed in this pipeline)` (D97) | exists |
| C6 | `helm-repo` | `helm … repo/chart --version X`, `chart --repo URL --version X` | IDX | exact `--version 1.2.7` | no digest form exists for classic repos | later (M7+) |
| — | — | `include: remote:` | — | — | candidate: GitLab `include:integrity` (SRI sha256). **Verify** before adding a kind | not planned |

Facts: Helm accepts digest refs `oci://…@sha256:`, `…:tag@sha256:` and `@sha256: --version v`
(pulled by digest and cross-checked against the version tag; mismatch errors) since 3.18.0; 3.17.x pulls `:tag@sha256:` by tag and `@sha256: --version` by digest without checking the version (plan review H1: `pkg/registry/client.go` `ValidateReference`). Sources: helm/helm PR #12690 and
https://helm.sh/docs/topics/registries/#installing-charts-with-digest. OCI chart tags map `+` → `_`
(helm/helm#10166). Chart manifests are served only for an OCI `Accept`. A docker-v2-only `Accept`
gets 404 (verified live on ghcr.io argo-cd 5.43.0). The digest to pin is the manifest digest, the
same value `helm pull` prints.

### helm plugin (`**/Chart.yaml`, `**/requirements.yaml`, `**/values.yaml`, `**/values[-.]*.yaml`, `**/helmfile.yaml{,.gotmpl}`, `**/helmfile.d/**/*.yaml{,.gotmpl}`; `.yml` variants)

| # | Kind | Location | Resolver | Output | Impossible / skipped | Milestone |
|---|---|---|---|---|---|---|
| H1 | `chart-dependency` | `Chart.yaml` (apiVersion v2) `dependencies[].version`, `requirements.yaml` (v1) | IDX for `https://` repos, OCI tag list for `oci://` (chart = `<repo>/<name>`) | `version: 1.2.7  # ~1.2`. An exact version that was written exactly stays unchanged (`ok`) | **no digest field** in Chart.yaml deps (feature request helm/helm#32133; verify its state). Editing makes `Chart.lock` stale: its `digest` is an aggregate hash over requirements, not per chart. Report follow-up `helm dependency update <dir>`. `file://`, empty repository, `git+` → skipped. `@alias`/`alias:` without a mapping → `skipped (unknown alias)`. Unparseable or empty version → skipped | M8b |
| H2 | `values-image` | key matching `/image$/i` with a string value `repo:tag[@sha256:…]` (any depth, any document) | OCI | `image: "repo:1.2@sha256:<d>"`, same as C1 **except** a tagless value (`image: nginx`, digest-only) → `skipped (no tag; the chart may supply it)` (D136) | value overlaps a masked `{{ }}` (§6.9) → `skipped (templated)` | M8a |
| H3 | `values-image` | map `image: {registry?, repository, tag\|version, digest?}` | OCI | an existing `digest:` key is filled (`digest: sha256:<d>`) and the tag kept. **No `digest:` key → `tag: "1.2.3@sha256:<d>"` by default** (O2, owner); opt-out `plugins.helm.values.tag-digest = false` → `skipped (no digest key)` | empty `tag` (chart uses `appVersion`) → skipped. `sha:`/`imageDigest` variants → skipped (later). Whether the chart's templates honour `digest` cannot be known from values alone | M8a |
| H4 | `helmfile-release` | `releases[]`/`templates{}` `{chart: repo/name\|oci://…, version}` + `repositories[]` (`oci: true` ⇒ OCI) | IDX / OCI | `version: 1.2.7  # ~1.2`. OCI opt-in (`helmfile.oci-digest`): `version: 1.2.7@sha256:<d>` | local charts, `{{ }}` values → skipped. Writing `helmfile.lock` → no, report follow-up `helmfile deps`. OCI digest needs a helmfile release that contains PR #2398 (merged 2026-02-12) | M8c |
| H5 | — | `Chart.lock`, `helmfile.lock`, index `digest` of a `.tgz` | — | never written | Helm reads no chart-content digest from Chart.yaml or helmfile | — |

**M8 note (K, owner O8, D120):** the repository keys `plugins.helm.values.tag-digest` and
`plugins.helm.helmfile.oci-digest` were removed until the kinds that read them exist (setting them is an
unknown-field error). Their meaning, for M8a/M8c to re-add (with registry rows): `values.tag-digest` (bool,
default `true`, O2) — an H3 map image without a `digest:` key gets `tag: "1.2.3@sha256:<d>"`; `false` →
`skipped (no digest key)`. `helmfile.oci-digest` (bool, default `false`) — an H4 OCI release is written as
`version: 1.2.7@sha256:<d>` only when `true` (needs helmfile with PR #2398).

**M8a as built (D132–D155; plan `docs/plans/m8a-helm-values.md`, §C, §D, §F).** Only `values-image` is compiled (D133). Default files are the four values globs, `**/values.yaml`, `**/values.yml`, `**/values[-.]*.yaml`, `**/values[-.]*.yml`, with no Chart.yaml-sibling requirement (D134); Chart.yaml, requirements and helmfile globs arrive with M8b/M8c. A walked file that gitlab-ci also claims is a per-file error, exit 2 (D135). `values.tag-digest` is back (D142, §7.1); `helmfile.oci-digest` stays removed until M8c.
- **H2 tag required (D136):** `image: nginx` and digest-only strings → `skipped (no tag; the chart may supply it)`. This is the one exception to "same as C1": charts often complete an empty tag from `.Chart.AppVersion`, so `latest` would pin the wrong image (orchestrator decision on §L item 7). Written tags are quoted (D139).
- **H3 map (D137, D138, D144):** the reference is `{registry}/{repository}` (`{repository}` alone when the registry is empty), then `:{tag}` (the `tag` field, else `version`) and `@{digest}`. A map resolves against its own registry only: with a non-empty top-level `global.imageRegistry` in the file, a map without its own `registry` → `skipped (global.imageRegistry set)`. Digest keys: an existing `digest:` is filled with `sha256:<d>`, and a block null is filled by an insertion at the key's `:` (D140); `sha:` is supported in bare-hex form (D146; kube-prometheus-stack renders `@sha256:{{ .sha }}`); `imageDigest` → `skipped (unsupported digest key: imageDigest)`, still later. Skip precedence and exact reason texts: plan §F.7 (D145); a skipped map's row shows the composed reference (D154). Anchored written fields, an image map whose own anchor is aliased, and maps with a `<<` merge key → `skipped (anchored value)` / `skipped (merge key)` (D152). An image key whose parent map has `tag`/`version`/`digest`/`sha`/`imageDigest` but no `repository` (the ingress-nginx `controller.image` shape) → `skipped (image map without repository key)` (D153).
- **Charset guard (D148):** written tag `^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$`, digest `^sha256:[0-9a-f]{64}$`, sha `^[0-9a-f]{64}$`; otherwise `unresolved (internal: unsafe edit)`.
- **Behaviour change (D155):** helm is on by default. After an upgrade `--check` can exit 1 on an unpinned image in any walked `values*.yaml` (vendored subcharts included), and a run without `--check` rewrites those files and contacts their registries. Opt-outs: `[plugins.helm] run = false`, `--skip helm`, `kinds = { values-image = false }`, and a narrower `files` or an `ignore` for vendored subcharts. README **Behaviour changes (M8a).**

Helm facts: dependency `version` is a Masterminds semver constraint (`~ ^ x * >= < - ||`). The
highest stable version that matches wins, and prereleases are excluded unless the constraint names
one. A YAML-unquoted `1.2` must be read as raw text, never as a float. `index.yaml` entries carry
`created` (RFC3339), which serves as the release time. It is ignored when missing or zero, and it is
unreliable when the index was regenerated without `--merge`. Helm-pushed OCI charts carry the
`org.opencontainers.image.created` manifest annotation. Sources: https://helm.sh/docs/topics/charts/,
helm/helm `internal/resolver/resolver.go`, `pkg/repo/v1/index.go`; Renovate `helm-values` and `helmfile` managers.

### github-actions plugin (future; `.github/workflows/*.y{a,}ml`, `action.y{a,}ml`)

| # | Kind | Location | Resolver | Output | Skipped | Milestone |
|---|---|---|---|---|---|---|
| A1 | `action` | `uses: o/r[/path]@v4` (steps, reusable workflows) | GH | `uses: o/r@<sha40>  # v4` | `./local`, `$`-expressions | M9 |
| A2 | `docker-action` | `uses: docker://alpine:3.20` | OCI | `docker://alpine:3.20@sha256:<d>` | — | M9 |
| A3 | `container` | `container:`/`services.*.image` | OCI | same as C1 | `${{ }}` | M9 |

## 5. Approaches

### 5.1 Plugin split

| | A. **by file format** (chosen by owner) | B. by artifact kind | C. one tool per file × artifact |
|---|---|---|---|
| Plugins | gitlab-ci, helm, github-actions | images, charts, git-refs | gitlab-images, gitlab-components, helm-values, … |
| Scanners | one per grammar (N) | every plugin parses every format (N×M) | N×M |
| Same file edited by | exactly one plugin | several, so splice conflicts | several processes, so racing writes |
| User toggle maps to | ecosystem ("no helm here") | artifact type | both, fine-grained |
| Shared resolver cache | in-process | in-process | none |
| Prior art | ratchet parsers, Renovate managers | — | Renovate #21446 (two managers for one file confuse users) |

**Why A:** the owner chose it. It is also the only option where a file has exactly one owner, so
byte-exact splices never conflict. Any artifact kind that shows up in several formats (OCI images
are in all three) is shared through core helpers (`oci::pin_inline_image`), not through plugins.

### 5.2 Plugin mechanism

| Option | Standalone | HM toggle | One pass + shared cache | Cost | Verdict |
|---|---|---|---|---|---|
| (1) one binary, all plugins compiled in, toggled by config | subcommand + argv[0] alias | config (Cachix hit) | ✓ | lowest | **base** |
| (2) (1) + one cargo feature per plugin (default = all) | + trimmed builds | config, or "not installed" via `.override` | ✓ | per-feature CI build | **add on top of (1)** (my call) |
| (3) separate `pin-toolkit-<p>` binaries + dispatcher (cargo/git style, JSON protocol) | ✓✓ | `home.packages` | ✗: subprocesses, no shared cache, one tag can yield two digests, versioned protocol | high | reject. The JSON report stays a possible external-plugin contract later |
| (4) dylib / WASM components | ✗ | plugin files | ◐ | no stable Rust ABI; WASI networking/credentials; wasmtime adds MBs | reject. `scan` is pure text → targets, so a WASM adapter remains possible later |

Size note: almost all binary bytes come from tokio, reqwest, rustls and serde, which every plugin
shares. Trimming saves only KBs.

## 6. Architecture

### 6.1 Workspace

```
Cargo.toml                 [workspace] members = ["crates/*"], resolver = "3"; [workspace.package] version, edition = "2024"
crates/pin-core/           lib: oci/{image_ref, chart (M7), chart_decide [oci] (M7), registry [oci]}, gitlab [gitlab], helmrepo [helm-repo] (M8b), github [github] (M9),
                           ver/{docker,semver,age}, git (is_commit_sha), text (LineIndex), edit, yaml (§6.9), report, plugin, run, config,
                           cli (clap Args, feature "cli").  [x] = resolver cargo feature (D36); default features = none
crates/pin-gitlab-ci/      lib: discover (on core::yaml from M5c-y), policy, `GitlabCi: Plugin`; C5 (M7): shell, helm_cmd, script, helm_oci; pin-core features oci + gitlab
crates/pin-helm/           lib (M8a, built): oci + yaml; helm-repo with M8b   crates/pin-github-actions/   lib (M9): oci + github
crates/pin-toolkit/        bin `pin-toolkit`; features gitlab-ci, helm, github-actions (`default = ["gitlab-ci", "helm"]` as built in M8a, D132; github-actions joins in M9); argv[0] dispatch
pin-ci-images.sh extract-docker-pins.py config.js   repo root, unmodified (oracle, kept while useful)
flake.nix nix/             M6
```

**As built (M5d):** `config` and `cli` live in `pin-toolkit`, not in pin-core (T-D2): the repo schema
validates `[plugins.<id>]` for known but unbuilt plugins from pin-toolkit's static `KNOWN` list
(`known.rs`), and the core must not know plugin ids (D10). pin-toolkit = lib (`execute(Process, tune)
-> Output`, `main_with`; `cli`, `config/{mod,repo,env}`, `known`, `enable`, `walk`) plus a thin
`[[bin]] pin-toolkit`; the process env is read only in `Process::from_os()`. Features:
`default = ["gitlab-ci"]` (the only plugin crate so far). pin-core has no `config`/`cli` modules; it
gained the feature `test-support` (dev-dependencies only, D38).

### 6.2 Core interface (one design)

The plugin owns *where* targets are (a pure scan) and *policy*: how a resolver decision becomes
splices, catalog-managed skips, host gates, the values digest-key heuristic. The core owns
resolvers, the cache, edits, file I/O, the report and exit codes. There is no core `Reference`
or `PinStyle` enum. Format-specific policy would turn it into a grab-bag, and the resolvers are
shared through `Ctx` anyway.

```rust
// pin-core::text / edit — byte-exact edits
pub struct LineIndex { /* line starts via split_inclusive('\n'); line_end() excludes "\r\n" (fixes R2) */ }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Splice { pub start: usize, pub end: usize, pub text: String }   // start == end ⇒ insertion
pub fn apply(text: &str, s: &[Splice]) -> String;  // end-first; equal-start insertions keep source order
pub fn coalesce_comments(s: Vec<Splice>) -> Vec<Splice>; // same-offset "  # a" + "  # b" → "  # a, b" (fixes R1)
pub fn requote(old_token: &str, new_value: &str) -> String;                 // today's splice_replace
pub fn trailing_comment(text: &str, line: usize, token_end: usize, orig: &str) -> Option<Splice>; // None if '#' already after token
// as built (M4b-2, D75):
pub fn existing_comment(text: &str, lines: &LineIndex, line: usize, token_end: usize) -> Option<Range<usize>>; // body of the last ` #`/`\t#` comment after the token
pub fn version_comment(text: &str, lines: &LineIndex, line: usize, token_end: usize) -> Option<Range<usize>>;  // existing_comment if one item (no whitespace, `,#"'{}[]`)
pub fn comment_insert(lines: &LineIndex, line: usize, token_end: usize, orig: &str) -> Option<Splice>;        // "  # orig" at the line end, also after a comment (G1 M2)
// later: insert_line_after(..) (only if a digest-key insertion mode is ever added)

// pin-core::plugin
pub struct KindSpec { pub id: &'static str, pub default_on: bool, pub help: &'static str }
pub struct Finding {                       // one reference, resolved
    pub line: usize,                       // 0-based; sort key
    pub kind: &'static str,
    pub reference: String, pub old: String, pub new: Option<String>,
    pub status: Status, pub reason: Option<String>,
    pub edits: Vec<Splice>,                // empty unless pinned/updated
    pub follow_up: Option<String>,         // e.g. "helm dependency update charts/app"
}
pub struct ScanError { pub line: Option<usize> /* 1-based */, pub msg: String }  // the file does not parse (§6.9)
pub trait PluginMeta {                     // shared by Plugin and DynPlugin: one method set, no ambiguity
    fn id(&self) -> &'static str;                         // "gitlab-ci": config key, subcommand, report field
    fn kinds(&self) -> &'static [KindSpec];
    fn default_files(&self) -> &'static [&'static str];   // globs
}
pub trait Plugin: PluginMeta {             // no Send bound: futures are joined, never spawned (as today)
    type Target;
    fn scan(&self, path: &Path, text: &str, on: &KindSet) -> Result<Vec<Self::Target>, ScanError>; // PURE; sorted (line, start); Err = no partial targets
    async fn resolve(&self, ctx: &Ctx, text: &str, t: &Self::Target) -> Finding;
}
pub trait DynPlugin: PluginMeta { /* plan(ctx, path, text, on, concurrency) -> LocalBoxFuture<Result<Vec<Finding>, ScanError>> */ }
impl<P: Plugin> DynPlugin for P { /* scan (Err → returned, nothing resolved) → bounded join of resolve, as today's join_all + semaphore */ }

// pin-core::run
pub struct UpdatePolicy { pub enabled: bool, pub allow_major: bool, pub min_age_days: u32, pub unknown_age: AgePolicy }
pub struct Ctx {                           // small: policy + memo + lazily built resolvers (D36)
    pub update: UpdatePolicy, pub now_unix: i64,
    env: ResolverEnv,                      // tokens, host bindings, CA files: read once from env (+ global [hosts] from M5e')
    memo: Memo,
    #[cfg(feature = "oci")]       oci: OnceCell<Result<RegistryClient, String>>,
    #[cfg(feature = "gitlab")]    gitlab: OnceCell<Result<GitLabHosts, String>>,
    #[cfg(feature = "helm-repo")] helm_repos: OnceCell<Result<HelmRepoClient, String>>,   // M8b
    #[cfg(feature = "github")]    github: OnceCell<Result<GitHubClient, String>>,        // M9
}
impl Ctx {                                 // resolve entry points (D38): the only resolver access for plugins and core policy
    #[cfg(feature = "oci")] pub async fn oci_digest(&self, r: &ImageRef) -> Result<String, RegError>;
    #[cfg(feature = "oci")] pub async fn oci_tags(&self, r: &ImageRef) -> Result<Vec<String>, RegError>;
    #[cfg(feature = "oci")] pub async fn oci_tag_times(&self, r: &ImageRef) -> Result<BTreeMap<String, i64>, RegError>;
    #[cfg(feature = "gitlab")] pub async fn gitlab_resolve(&self, host: Option<&str>, project: &str, git_ref: &str) -> Result<String, String>; // None = primary
    /* helm-repo (M8b) and github (M9) entry points alike. The lazily built clients (oci(), gitlab(), …) and GitLabHosts are crate-private */
}
pub struct RunOptions { pub dry_run: bool, pub check: bool, pub concurrency: usize }
pub enum FileError { Read { path: String, msg: String }, Parse { path: String, line: Option<usize>, msg: String }, Write { path: String, msg: String } }
pub async fn pin_file(p: &dyn DynPlugin, ctx: &Ctx, path: &Path, on: &KindSet, o: &RunOptions) -> Result<Vec<Row>, FileError>;
pub async fn run(routes: &[Route], ctx: &Ctx, o: &RunOptions) -> Report;

// pin-core::oci [feature oci] — today's resolve_image policy, minus the tokens
pub enum ImageDecision { Current, Pin { digest: String }, Update { tag: String, digest: String }, Skip(String) }
pub async fn decide_image(ctx: &Ctx, r: &ImageRef) -> Result<ImageDecision, String>; // Err = today's exact unresolved text
pub async fn pin_inline_image(ctx: &Ctx, text: &str, line: usize, start: usize, end: usize, value: &str, kind: &'static str) -> Finding;
// pin-core::gitlab: GitLabClient::resolve(project, ref) -> Result<Sha, GitLabError>;
//   as built (M4b-2, D76): GitLabClient::tags(project) -> Result<Vec<git::Tag>, GitLabError> (all pages via x-next-page)
// pin-core::git (no feature): is_commit_sha() — shared by gitlab (C3/C4) and github (M9);
//   Tag { name, commit, created_unix: Option<i64> } (M4b-2; public because `gitlab` is crate-private, D38)
// pin-core::run [feature gitlab]: Ctx::gitlab_tags(host: Option<&str>, project) -> Result<Vec<Tag>, String> (memo, D45); Ctx::gitlab_primary()
// pin-core::ver: docker::{parse, compare, pick_latest_stable}; age::{parse_rfc3339_unix, is_old_enough, Pick, pick_dated (M4b-2, D77)}; semver::{Version, Constraint} (M8b)
// pin-core::report
#[derive(Serialize)] #[serde(rename_all = "lowercase")] pub enum Status { Pinned, Ok, Updated, Skipped, Unresolved }
pub struct Row { plugin, kind, file, line /*1-based*/, reference, old, new, status, reason }
```

Rules:
- **One file = one plugin.** An explicit subcommand routes the file. Otherwise the file must match exactly one enabled plugin's globs. Zero or several matches on an explicit path is exit 2 with a hint. On a directory walk, files nobody claims are ignored.
- Within one file, the core rejects overlapping splices: both findings become `unresolved (internal: overlapping edits)`. Same-offset comment insertions coalesce into one comment (R1 fix).
- Partial writes stay as today: an `unresolved` row does not block the other splices in the same file.
- A `ScanError` makes `pin_file` return `FileError::Parse`: no rows, nothing resolved or written. The run records it under `plugins.<id>.errors`, exit 2 (§6.5, §6.9; from M5d).
- **Plugins resolve only through the `Ctx` entry points (D38)**, and so does core policy such as `decide_image`. The memo (§6.7) and the host/token binding (D31, D37) live behind them, in one place. The plugin still checks its host gate before calling.
- Error texts carry over as the starting point: digest errors report the inner message, tag-list errors read `tag list: {e}`, GitLab errors use `e.to_string()`. Any change shows in a snapshot diff.
- **Lazy, feature-gated resolvers (D36).** Each resolver is a pin-core cargo feature; its HTTP deps are optional behind it. A client is built on first use (`std::cell::OnceCell` suffices: futures are joined, never spawned), so a run without helm targets never builds `HelmRepoClient`. A construction error (e.g. unreadable CA file) is cached and makes every reference that needs it `unresolved (<error>)`, exit 1. Config errors stay eager (exit 2). Plugin crates enable only the features they need; no extra crates.

**As built (M5d):**
- `Plugin::resolve(&self, ctx, src: &Source<'_>, t)`. `Source { path, text, lines: LineIndex }` is built
  once per file in `DynPlugin::plan` (review L3); `trailing_comment(text, lines, line, token_end, orig)`.
- `Selection { kinds: KindSet, ignore: RefPatterns }` replaces `on: &KindSet` in `plan` and `pin_file`.
  `Plugin::ignore_key` (default `None`) gives a target's key: gitlab-ci uses the value with quotes
  stripped, and `{project}@{ref}` for includes (T-D17). `*` (any run, incl. `/` and empty) and `?`
  match the whole key. Ignored targets have no row and are never resolved.
- `run::{Route { plugin, sel, path, display }, run(routes, ctx, RunOptions) -> Report}`: sequential over
  routes; a `FileError` becomes `ErrorEntry { file, line, message }` under its plugin; never stops early.
  `pin_file` writes only the edits of `pinned`/`updated` findings (review L2).
- One file = one plugin, as built (T-D10): an explicit file with a subcommand or alias is claimed
  regardless of globs; in all-plugins mode an explicit path claimed by 0 or 2+ enabled plugins is fatal
  before the run (exit 2). A **walked** file claimed by 2+ plugins is a per-file `ErrorEntry` under the
  first claimant (compiled order): not routed, the other files run, exit 2 (PR-L11).
- D38: the raw `RegistryClient`, `Creds`, `GitLabClient`, `GitLabHosts`, `Ctx::with_oci/with_gitlab` and
  `ResolverEnv::from_process` are `#[doc(hidden)] pub` only under the pin-core feature `test-support`,
  which only dev-dependencies enable; `scripts/gate.sh` checks it (`cargo check -p pin-gitlab-ci -p
  pin-toolkit`; `cargo tree -e normal,build` must succeed and not show `test-support`; every cargo call
  `--locked`).
- Kind ids are constants (`pin_gitlab_ci::{IMAGE, SERVICE, COMPONENT, INCLUDE}`, review L10);
  `PinTarget::Image` carries its `kind` (`service` under `services:`, else `image`).

### 6.3 One-pass run

1. Load the config (§7) and build `Ctx`: env and host bindings, an empty memo, `now`. No resolver client is built yet (§6.2).
2. Inputs: explicit files and directories, or the git root (falling back to cwd). Walk with `.gitignore` respected (the `ignore` crate), match each enabled plugin's `files` globs, sort paths.
3. Per file, sequentially as today: read once. Run `plan` (scan → resolve, with at most `--concurrency` in flight). Stable-sort by line. Check for overlaps. Unless `--dry-run`/`--check`, apply the edits and write only if there is at least one splice.
4. Merge rows, per-plugin summaries, follow-ups and per-file errors into one `Report`. Render it and exit (§6.5).

A file that fails to read, parse (§6.9) or write is recorded under `plugins.<id>.errors`. The other files and plugins continue, and the exit code is 2.

**As built (M-P, P §5; D161, D163, D165, D166, D172, D178, D182):** a **project** is a directory with a `.git` entry (a directory or a file: clones, submodules, worktrees; a symlink counts when its target exists, a dangling one does not). Each walked or explicit file belongs to the innermost project above it (`walk::Input.project`, memoised per directory), and its `rel` is the path relative to that project's root. A file in no repository belongs to a **loose** project: the cwd when cwd and file are both loose, else the walk base (for an explicit file, its own folder). One walk serves every project; nothing is walked twice (P §5.3). The **start project** is the cwd's project (the root's with `--repo-root`); its `walk.gitignore` (the run-level value when its own config failed) governs discovery for every walk base, and a nested project whose own value differs gets one warning, `project {display}: walk.gitignore = {v} from its config does not apply in a run started in {start display}; run inside it` (D172). A `.ignore` line hides a folder always; a `.gitignore` line does so inside a git repository when `walk.gitignore` is on. Each project's own `.pin-toolkit.toml` is its repository file; `--config`/`PIN_TOOLKIT_CONFIG` replaces every project's file and `--no-config` reads none. An explicit file uses its own project's config, wherever the run starts (`pin-toolkit ../b/x.yml` uses b's). On Unix a loose root's `.pin-toolkit.toml` is read only when the current user or root owns it, and a `.git` entry spares its folder only when the current user or root owns that entry (D178, D182).

**As built (M5d, T-D23):** the git root is the first ancestor of the cwd (incl.) with a `.git` entry,
else the cwd. `ignore::WalkBuilder` with `hidden(false)` (keeps `.gitlab-ci.yml`, `.gitlab/`) and `.git`
filtered; ignore files at the crate defaults (`.ignore`; inside a git repository `.gitignore`,
`.git/info/exclude`, the global excludes), so results can differ per machine. Only regular files;
symlinks are not followed in a walk, an explicit symlink is used as given. Globs (globset,
`literal_separator(true)`) match the path relative to the git root; for an explicit directory outside
the git root, relative to that directory's own git root, else to the directory itself (review-2 M1,
main); for an explicit file outside the git root, the same rule applied to its parent directory (M5d
final L1, main). Paths are normalised lexically (`.`/`..`, no file-system access) and deduplicated by the
normalised absolute path: the first spelling is shown, the input stays explicit if any spelling
was (review-2 M2), and the relative path from the outermost base wins (bases are ancestors of the file),
so the claim does not depend on argument order (M5d final L1). Display: relative to the cwd for walked files (`../.gitlab-ci.yml`), as passed for
explicit ones; routes are sorted by display. A walk error (e.g. an unreadable directory) is a per-file
`ErrorEntry` under the first enabled plugin (exit 2); a bad line in an ignore file is a stderr warning
`pin-toolkit: warning: {file}:{line}: {message}`, exit unaffected (review-2 L3, main). Files run
sequentially (T-D20); the memo (§6.7) makes repeated refs cheap.

**As built (DF1 fix batch 1, D62, D63; `.superpowers/sdd/2026-11-12-df1-fixes/design.md` §1–§2):**
- **Walk start (D62).** Without PATHS the walk starts at the **current directory**, not the git root:
  running in a subfolder means "this part of the repo". `--repo-root` (CLI only, global flag, no config
  or env key) starts it at the git root, the M5d behaviour. `--repo-root` with PATHS → exit 2,
  `pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)`; `config show` and
  `plugins` ignore it (they do not walk). Without a git repository root = cwd, so both are the same.
- **What stays root-relative.** `.pin-toolkit.toml` is still found at the git root, and the `files`
  globs still match the path relative to the git root (`Input.rel`), wherever the walk starts. (Design
  §1 also lists the `ignore` patterns here; they match reference keys, not paths, so they are
  location-independent anyway.) **Display paths stay relative to the cwd** (clickable from where you stand); the
  owner's option text said "relative to the git root", main overruled that. The D62 rule in words:
  *the walk starts where you stand; what is matched and configured is anchored at the git root; what
  is printed is relative to where you stand.*
- **Gitignore opt-out (D63).** `[walk] gitignore = false` (global or repo file),
  `PIN_TOOLKIT_GITIGNORE=false` or `--no-gitignore` (presence-only) turn off git's ignore sources:
  `WalkBuilder::git_ignore(g).git_global(g).git_exclude(g)`. `.ignore` files stay honoured, the
  per-repo escape hatch. `hidden(false)` and skipping `.git` are unchanged. The flag applies to the
  default walk and to explicit directories; an explicit file is never filtered. Precedence is the usual
  global < repo < env < CLI, so `PIN_TOOLKIT_GITIGNORE=true` can turn a repo's `false` back on.
- **The ignored-directory edge.** A walk that starts inside a git-ignored directory lists its files: the
  `ignore` crate does not apply a parent's rule to the walk's own start directory (spike
  `.tmp/df1fix-spike`). Documented as "you asked from there". Anchored parent rules for deeper paths
  still apply.
- Code: `walk::WalkOpts { from_root, gitignore }` (default `{ false, true }`),
  `walk::inputs(cwd, root, paths, opts)`; `lib.rs::run_mode` raises the usage error before the walk.

**As built (V1a, D284–D287, D291, D292):** per project, every routed file is read once before any resolution (VD43). One physical file under two names is one entry, read once: two routes share an entry when their canonical paths are equal, or, on Unix, when they are hard links (equal `(dev, ino)`, both `nlink > 1`); a symlink is therefore one entry with its target (D291, as amended). One pass per plugin in first-route order plans its files, then writes each one once; a later name of one file plans on the bytes an earlier name wrote. Rows and errors are merged in route order. Step 3's "per file, sequentially" and "Files run sequentially (T-D20)" now hold per plugin pass.

### 6.4 Merged report

Toolkit JSON keeps pin-ci's `{results[], summary}` shape and status strings and adds fields. That is
continuity of design, not a compatibility promise (D33); the schema is stable from the first release:

```json
{ "schema_version": 1,
  "results": [ { "plugin": "helm", "kind": "chart-dependency", "file": "charts/app/Chart.yaml", "line": 12,
                 "reference": "postgresql ~12.1.0", "old": "~12.1.0", "new": "12.1.9", "status": "pinned" } ],
  "summary": { "pinned": 1, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0 },
  "plugins": { "helm": { "summary": { "pinned": 1, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0 }, "errors": [] } },
  "follow_ups": [ "helm dependency update charts/app" ] }
```

Human output: the pin-ci line format (`file:line  status  old -> new  # reference`), with
`plugin:kind` added after `file:line`, then the pin-ci summary line. When more than one plugin ran,
one summary line per plugin follows, then `follow-up: …` lines. A disabled kind produces **no row**:
disabling it was an explicit choice, and `config show` (M5e') reports it.

**As built (M-P, D166–D170, D176; `Report.projects`, D167):** JSON gains `projects`, one entry per reported project, `{root, group_files: [], repo_file, summary}`: `root` is the display relative to the cwd, `repo_file` the file read (`null` when none), `group_files` stays empty until M-G. A project is reported when it has at least one routed file or a config error; the toolkit always sets the field (`[]` when nothing is reported). Rows of all projects merge through `Report::absorb` (stable sort by file display; summaries and follow-ups recomputed). The `plugins` keys are the start project's plan ids together with the routed projects' ids (D176; the run plan's ids when that set is empty). The human report adds one `project {root}: {summary}` line per reported project, only when there is more than one (a one-project run is byte-identical). A config-error project has a zero summary and no error count (§14.1).

**As built (M5d, T-D21, T-D22):**
- Human: `{file}:{line}  {plugin}:{kind}  {status}[ ({reason})]  {old} -> {new|-}  # {reference}`, then the
  unchanged total line `pinned: …, ok: …, updated: …, skipped: …, unresolved: …`, then one `{plugin}: pinned: …`
  line per plugin when more than one plugin **ran** (`Report.ran`: plugins with ≥ 1 routed file or row;
  a plugin that only carries conflict or walk errors does not count, review-2 L7), then
  `follow-up: {text}` lines (dedup, first seen). Per-file errors go to **stderr** in both modes as
  `pin-toolkit: {file}[:{line}]: {message}`.
- JSON: key order `schema_version, results, summary, plugins, follow_ups`; row keys
  `plugin, kind, file, line, reference, old, new, status[, reason]`; `plugins.<id> = {summary, errors}`;
  `errors[i] = {file, line?, message}`. The `plugins` keyset equals the **enabled** plugins: the toolkit
  seeds it from the enablement plan, so an empty repo gives each enabled plugin a zero summary and
  `errors: []` (main, review-2 L7). Each plugin's errors are sorted by `(file, line)` regardless of
  origin (read/parse/write, walk, conflict; main); stderr uses the same order.
- pin-core: `Report::assemble(rows, ran, errors)`, `Report::exit_code(check)`, `render_human`, `to_json`.
- Fatal errors (exit 2 before the run): stderr `pin-toolkit: {msg}`, **stdout empty, also with `--json`**.

**As built (M-O, D215–D242; P §10, V §15.1 row 5):**
- JSON gains two additive keys, `schema_version` stays 1. A row's `reason_class` (after `reason`) is on every `skipped` and `unresolved` row and only there; it is one of `moved, trust, follow, error, shared, outside, unknown-value, frozen, policy, off` (declaration order = summary order, D217; today's producers emit `moved, trust, error, policy, off`; `follow`, `shared`, `outside`, `unknown-value`, `frozen` have no producer until V and M-G). The top-level `warnings` (after `follow_ups`, before `projects`, D220) is always present in a run, `[]` when empty: `{class, file?, line?, message}`, the stderr warnings only (never notes or the summary), settled once (sorted by `(file, line, message, severity, class)` with file-less first, deduplicated on `(severity, file, line, message)`, D221, D239), the same vector that feeds stderr (D237). Its classes: `config`, `trust`, `moved` (`follow` exists in the type; `other` is reserved). Both class sets are open (D242); `message` is not a stable text. A fatal run prints no JSON. Plugin-crate drivers leave `warnings` out (D220).
- Human stdout: `-q` hides the `ok` and `skipped` rows; the totals, per-plugin lines and follow-ups are unchanged (D224). `--json` and the exit code do not depend on the level or the summary switch.
- stderr, in order (D221): `debug` lines (live), notes (`-v` and above), error lines, then the **summary block** (default and above, `summary = true`, only when it has content: a skipped or unresolved row or a warning) or, with the block off, the warnings alone. Block: a header `pin-toolkit: summary: {s} skipped, {u} unresolved, {w} warning(s)` and one `pin-toolkit: summary: {class}: {n} skipped[, {m} unresolved] ({explanation})[: {sites}]` line per class in declaration order, sites `file:line` (≤ 3 and `, … +{n} more` at default, all at `-v`, none for `off`), the warnings inside, an orphan-note line last (hook `Report.orphans`, filled by V1d, D223); explanations fixed by D241 (`explanations_are_fixed`). Counts come from the rows' `status`, not from the class (a classless row in a release build is still counted, D238 residual). Fatal exit: the diagnostics so far, then the fatal line, no block (D225, amended by D235).
- Every stderr line passes one escaping point (`diag::line`); producers hand over raw text (D221). The unknown-environment-variable line and the `plugin … not in this build` lines are now `warning:` lines (D227); S3, S14 are `trust`, S12 `moved`, the rest `config` (D228). Walk and ignore-file warnings are structured `{file}:{line}:` (D236). The `run = false` notice for `--only` is decided after the run (D227).
- Debug: `--debug` (level `debug` ≥ `verbose`) also prints the verbose notes and, per image, one `pin-toolkit: debug: policy {file}:{line} {plugin}:{kind} where=… whose=… -> style=… update=… major=… min-age-days=… (…)` line (D232, D234: the display path, never the scratch directory).
- Not built (no producer or owner yet): the Diagnostics handle in `Ctx` (D216, V1e-1), PT-V13 notes and the VD61 feed (V1d), group-file notes (M-G, D233 hardcodes `group none`). The M-R gate text is built (D243–D279).

### 6.5 Exit codes

| Code | `pin-toolkit` (and every alias) |
|---|---|
| 0 | no `unresolved`, no error. With `--check`: also nothing would change |
| 1 | any `unresolved`. With `--check`: also any row that would be `pinned`/`updated` |
| 2 | fatal: usage or config error, a global-only key in the repo config, IO or YAML parse error in a file (§6.9), a plugin that is enabled but not compiled in, an explicit path claimed by 0 or 2+ plugins |

`--check` = `--dry-run` plus the exit-1 rule above. Its intended use is a CI gate. From M4b-2 it
also verifies that a `# <ref>` comment still resolves to the pinned SHA, like pinact's verify.

**As built (M4b-2, D14, D75):** no separate verify path. A pinned component/include SHA whose line
carries one version comment (`version_comment`, the target's comment place safe, no other
target of any kind on the line) is re-resolved in every run; a different SHA is a `pinned` row
(token re-pinned, comment kept), so `--check` exits 1 and writes nothing, and a plain run repairs it.
A SHA without such a comment stays `ok` without a request. `crates/pin-toolkit/tests/component_updates.rs`
(`check_verifies_comment_against_sha`) pins it.

**As built (M4b-3, D80–D82):** a mismatch is now a *moved* reference (§6.10), judged per class and source.
`block` (default for an exact git tag) → an `unresolved (tag moved: …)` row, nothing written, exit 1 in a
plain run and under `--check`; `warn`/`quiet` → the M4b-2 `pinned` row (token re-pinned) with the reason
and a `Notice` (a stderr warning, or a `-v` note), so `--check` still exits 1. The exit-code table is
unchanged. `check_verifies_comment_against_sha` now expects the `unresolved` row (the repair is
`--accept-moved`, `tests/moved_tags.rs` `accept_moved_repairs_then_check_is_clean`).

**As built (M-P, D168, D179, D181):** a project's own config error (read, parse or validation of its `.pin-toolkit.toml`, or an enable or moved-tags error from it) is a per-file error, exit 2, recorded under the first reported plugin's `errors` (no `line`); the other projects run and the report is printed. A nested project with a broken or future-version config fails the run even when it holds no CI file (hatches: `.ignore`, `.gitignore`; `--skip` is no hatch). Global, env, CLI and `--config`/`PIN_TOOLKIT_CONFIG` errors, and a CLI or env plugin-selection error, stay fatal (exit 2, stdout empty). When no plugin is enabled in the reported projects, a project's config error has no plugin to be listed under and is fatal as well (§14.1, L3).

**As built (M5d):** exit 2 is either fatal before the run (usage, config, an explicit path claimed by
0 or 2+ plugins, a requested plugin that is not in the build; stdout empty) or per-file (read, parse
or write error, walk error, walked file claimed by 2+ plugins; the report is printed). `Report::exit_code`
implements the table; `crates/pin-toolkit/tests/exit_codes.rs` pins it and recomputes it from the JSON.

**As built (M-O, D220, §6.4):** warnings, notes and the summary never change the exit code; it is the table above at every level (`levels_keep_exit_and_json`). `-q` does not hide the per-file errors (they are errors, exit 2).

### 6.6 Front-ends

- `pin-toolkit [OPTIONS] [PATHS]…` runs all enabled plugins. `pin-toolkit <plugin> …` runs one plugin, as does the argv[0] alias `pin-<plugin>`. Also `pin-toolkit plugins` (lists compiled-in plugins, kinds, effective enable state) and, from M5e', `pin-toolkit config show [--origin]`.
- Options: `--dry-run --check --json --update --update-major --min-age-days N --concurrency N --only/--skip <p,…> --pin [SELECTOR=]STYLE --config FILE --no-config --gitlab-host H`; added in DF1: `--repo-root --no-gitignore --image-path <PATH> --debug` (see the DF1 as-built list below).
- **No `pin-ci` legacy mode** (D33). M5d deletes the crate's `[[bin]] pin-ci`. `pin-ci` may remain only as a plain argv[0] alias of `pin-toolkit gitlab-ci` (toolkit flags, config, output and exit codes) if it costs no more than one dispatch entry and one symlink; otherwise it is dropped. The README says which.

**As built (M5d):**
- `pin-ci` is **kept**: one entry `ALIASES = [("pin-ci", "gitlab-ci")]`; `pin-<id>` for every id in `KNOWN`
  dispatches too (basename, `.exe` stripped). The symlinks ship with the Nix package and the release tarballs (as built, M6). `[[bin]] pin-ci`
  is deleted (7ec517a); its driver lives on as the test helper `crates/pin-gitlab-ci/tests/common/driver.rs`
  for the e2e, live and oracle tests (T-D25).
- clap derive; every option is `global = true`. A subcommand is recognised only before the first path
  (`pin-toolkit a.yml gitlab-ci` treats `gitlab-ci` as a path). clap's implicit `help` subcommand is kept,
  so a directory named `help` must be passed as `./help` (main). Usage and help always say `pin-toolkit`,
  also after an alias (review-2 L4).
- CLI `--only`/`--skip` with a subcommand or alias → exit 2 (`--only/--skip cannot be combined with a plugin
  subcommand`, T-D28). An unknown id in `--only` or `--skip` → exit 2. CLI and env lists are trimmed,
  empty items are dropped, and an empty list counts as unset (review-2 L1, N3).
- **M-C (D159, D199):** `--kind <p>:<k>=on|off` and `plugins.<id>.kinds` are removed without a hint (K's rule for old names): a kind is switched off by a rule, `--pin <p>:<k>=off` (§7.1 as built, M-C). `--pin [SELECTOR=]STYLE`, `--trusted-registry <ENTRY>` and `--own-path-api`/`--no-own-path-api` are new. Presence-only flags otherwise, no `--no-*` twins (T-D8).
- `plugins` prints `{id}: enabled|disabled|not in this build`, then per compiled kind
  `  {kind}: on|off — {help}` (T-D27). An `only` id that is not in this build does not fail it (a run
  exits 2): it lists, exit 0, with the stderr note `pin-toolkit: note: plugin {id} not in this build
  (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)` (M5d final L3, main). `config show` came in M5e'.

**As built (DF1 fix batch 1, D62–D66):** four new options, all `global = true`:
- `--repo-root`: without PATHS, walk from the git root instead of the cwd (D62, §6.3). CLI only;
  with PATHS → exit 2.
- `--no-gitignore`: also walk git-ignored files (D63, §6.3). Presence-only, no positive twin (T-D8);
  `[walk] gitignore` and `PIN_TOOLKIT_GITIGNORE` are its config and env forms.
- `--image-path <PATH>` (repeatable): also pin the image-valued key at this dot path, gitlab-ci only
  (D65). Concatenated with the repo file's `[plugins.gitlab-ci] image-paths` and de-duplicated. An
  invalid path → exit 2 (`pin-toolkit: --image-path: invalid path "im*ge": "*" must be a whole
  segment`).
- `--debug`: diagnostic lines on stderr, prefix `pin-toolkit: debug: ` (D66, §7.3);
  `PIN_TOOLKIT_DEBUG` is its env form. Not a config-file key, not a `Layer` field, not in
  `config show`. stdout is byte-identical with and without it.
- `--concurrency` defaults to **4** (was 8, D64).

### 6.7 Resolver cache

`Ctx.memo` is in-memory and lasts for one run. It is keyed by `(host, repo, tag)` for digests, `(host, api_repo, tag)` for chart manifest digests (`chart_digest`, separate from the image memo, M7 D92),
`(host, repo)` for tag lists and timestamps, `(host, project, ref)` for GitLab (`(host, project)` for its tag lists, M4b-2), the URL for helm
indexes, and `(owner/repo, ref)` for GitHub. Results **including errors** are cached, so one ref
cannot get two outcomes in a run. Concurrent identical lookups are coalesced. There is **no disk
cache**: freshness is the product. Revisit only if the Hub API limit (180 req/h per IP, used by the
M4b-1 age guard) bites. Existing per-client token caches stay.

**As built (M5d, T-D15):** `Memo<K, V> = RefCell<HashMap<K, Rc<tokio::sync::OnceCell<V>>>>` per entry
point, keyed by `(host, api_repo, effective_tag)` for digests, `(host, api_repo)` for tag lists and tag
times, `(host, project, ref)` for GitLab. Errors are cached (`RegError: Clone`, review L4); concurrent
identical lookups are coalesced by `OnceCell::get_or_init`. The registry client's repo-keyed tag-list
cache was removed (review-1 M1), so the memo is the one result cache; bearer tokens are cached per
`(host, realm, service, scope)` (review-1 H1).

**As built (DF1 fix batch 1, D64, D67–D69):** three more per-run memos and one piece of shared state,
all in memory, none on disk:
- **Credential lookups** are memoised per run by `(host, repository)` (`oci::creds::LookupMemo`, an
  `Arc<OnceCell<Option<Found>>>` per key): the tier walk (§7.3) and its `creds …` debug line run once
  per pair; "no credentials" is cached too.
- **Credential-helper answers** are memoised per run by `(helper name, server)`
  (`oci::creds::HelperMemo`, shared by every clone of `Helpers`): a helper runs at most once per server
  per run, lazily, only for a host that challenged; a failure is cached as "no credentials from that
  step" (D68).
- **Bearer tokens** are keyed `(host, realm, service, scope, cred_id)`: `cred_id` is the non-secret
  label of the credentials that obtained the token (tier, path, step, key or helper; `anonymous`
  without credentials), so per-repository credentials never share a token (D69).
- **Per-host cooldown** (D64): after a 429/503 schedules a retry, `not_before[host:port]` (port =
  `port_or_known_default`) keeps the later deadline; every later request to that `host:port` waits
  first, cut to its own 60 s wait budget. It lives in the client's `Net` (`Arc<Mutex<Cooldown>>`,
  shared by the client's clones); keys are per `host:port`, so `auth.docker.io` and
  `registry-1.docker.io` are separate. A give-up sets no cooldown. Not a result cache: the final
  error after the last attempt is cached by the memo above like any other error.

**As built (M4b-2, D76):** `Memos::gitlab_tags` memoises `Ctx::gitlab_tags` per `(host, project)`
(`None` keyed as the primary host), the whole paginated list (names, commit ids, `created_at`) in one
entry, errors included; D45 applies as for `gitlab_resolve`. A version comment is resolved through the
existing `(host, project, ref)` memo; the picked tag's SHA comes from the list (no second request).

### 6.8 Release age

`--min-age-days` (M4b-1, docker.io only via the Hub API) generalises to every resolver that has
timestamps: Hub API tags, `index.yaml` `created`, the OCI `org.opencontainers.image.created`
annotation, GitLab tag dates (M4b-2), GitHub (M9). When the age is unknown, `release_age.unknown =
"allow"` is the default. That matches today's documented no-op for non-docker.io hosts, and
`"block"` is the alternative. The default stays 0 (off) and 14 is documented as the recommended value.

**As built (M5d, T-D18):** `AgePolicy { Allow (default), Block }` in `UpdatePolicy::unknown_age`; the guard
is active iff `min_age_days > 0 ∧ (docker.io ∨ Block)`. Outside docker.io no timestamps are fetched, so
`Block` skips a reference that has an update candidate with `skipped (release age unknown ({host};
release_age.unknown = block))`; without a candidate it is pinned as usual. Set by `[release_age] unknown`
or `PIN_TOOLKIT_RELEASE_AGE_UNKNOWN` (`allow`/`block`, case-insensitive).

**As built (M4b-2, D77):** components and includes use the GitLab tag's `created_at` from the tag list;
null (lightweight tag) or unparseable → unknown → `release_age.unknown` (`allow`: eligible; `block`: not).
The guard is active iff `min_age_days > 0` (dates always come with the list). `ver::age::pick_dated`
is the double-pick of `decide_image` over a dated list: newest compatible candidate, else the newest
old-enough one, else `skipped (release age unknown ({host}; release_age.unknown = block))` when the
newest candidate's date is unknown, otherwise `skipped (release age: no candidate ≥ {d}d)`. `{host}` is
the component host or, for includes, the primary GitLab host. Images (`decide_image`) are unchanged.

**As built (M4b-3, D83, D84; T13 review M1):** a GitLab candidate's date is, in order: a release of that
tag present → max(tag `created_at`, release date) (`ver::age::merge_release_dates`); else the tag's
`created_at`; else, with `release_age.undated = "commit-date"`, the tag list's `commit.committed_date`
(`git::Tag.committed_unix`, `ver::age::fill_dates`); else unknown → `release_age.unknown`. The release date
is max(`created_at`, `released_at`). The release list (`GitLabClient::releases`, `Ctx::gitlab_releases`,
memo `(host, project)`) is requested iff `--update` ∧ the current version parses ∧ `min_age_days > 0` ∧
`release_age.releases` (default true; `ver::age::wants_release_dates`) ∧ a newer candidate exists
(`pick_latest_stable` ≠ current; final review L2: a ref already at its newest tag never asks, so a 403
cannot fail it), also when every candidate is dated (an annotated tag's `created_at` is the client-set
tagger date). 404 on page 1 → no release dates; 403 →
`unresolved (releases: not readable (403) — the token needs read access to releases, or set
release_age.releases = false)`; any other failure → `unresolved (releases: …)`. `pick_dated` is unchanged.
Remaining risk: an annotated tag without a release dates by its tagger date alone (§14.1).

### 6.9 YAML discovery (D32)

Discovery (finding targets and their byte spans) uses the span-preserving event parser
`saphyr-parser` 0.3.x (MIT OR Apache-2.0, MSRV 1.85, +2 crates: saphyr-parser, arraydeque). Edits
stay byte splices on those spans (§6.2); the parser never writes. Spike S2 (2026-11-10) reproduced
all 37 `discover()` targets of `tests/fixtures/*.yml` and `ci/.gitlab-ci.yml` at identical bytes,
given the fix-ups below. Rejected: `yaml-rust2`, `marked-yaml` (start marker only, no end).

`core::yaml` = parser + a hand-rolled fix-up layer (built in M5c-y, pin-core feature `yaml`; `saphyr-parser`
is optional, so pin-core without the feature has no parser dependency):

| Parser fact (S2, saphyr-parser 0.3.3) | `core::yaml` handling |
|---|---|
| `Marker::index()` counts **chars**; a BOM counts as char 0; `col()` on line 1 excludes the BOM; `ScanError` says "byte N" but N is a char index | one char→byte table per file (`char_indices` + `len`); use `index()` only, never `col()` |
| quoted-scalar span end overshoots into trailing spaces and `# comment` (in flow also a space before `]`/`,`). Upstream bug in `scan_flow_scalar`; the start is correct | re-scan from the start to the closing quote (skip `''` and `\x` escapes) |
| scalar spans include node properties `&anchor `, `!tag ` | skip the properties, only when the event carries an anchor or a tag (block content may itself start with `!` or `&`). The skip also crosses line breaks and `#` comments between the property and the token, and every skip stops at the parser's span end |
| no comments in events; anchor names absent (numeric ids); merge keys `<<:` not expanded | trailing-comment detection stays hand-rolled (`edit::trailing_comment`). Aliases (`Event::Alias`), merge keys and `!reference […]` are **not targets**: the bytes live at the definition |
| after the first `ScanError` the iterator repeats it (sticky); unquoted `{{ … }}` mis-parses as flow mappings **without** an error | templated files (helm values, `.gotmpl`): with `ScanOpts { mask_templates: true }` every `{{…}}` (non-greedy, may span lines; an unclosed `{{` is left alone) becomes spaces, **keeping `\n` and `\r`**, before parsing: byte offsets and line numbers (also in error lines) stay exact. `ScalarRef.templated` is set when a non-empty span overlaps a masked range, **or when a plain scalar touches one across same-line blanks** (`image: nginx:1.25-{{ .v }}`, `{{ .r }}/nginx:1.25`, `a: x {{ y }}`; the masked bytes are blanks, so the parser's token ends or starts at the template, while Go renders one scalar; a flow separator, a comment or a line break ends the touch; review M1); the consumer decides (helm: `skipped (templated)`, M8a). An unquoted `key: {{ x }}` parses without error as an empty value that is **not** flagged: M8a must report it. gitlab-ci does not mask (GitLab CI is not Go-templated) |
| block scalars (`\|`, `>`) span the content only, header excluded; with properties the span starts at the properties instead. Either way it runs past the content to after the trailing break and the next line's indentation | the span is the content: with properties the header line and the blanks after it are skipped so it starts at the first content byte (without properties it is never skipped); the end is trimmed to the last non-blank byte, so a block span never reaches into the next line. Never spliced: `skipped (block scalar)` at a target path |
| a plain scalar with an empty value (`key:`, flow `{k}`): the parser's span is the **next** token (`}`, `, `) | an implicit null is an empty `Plain` scalar with `value == ""` and an **empty span** `s..s` at the start of the parser span: block → the key's `:` (on the key's line); flow → the start of the next token (`}` or `,`); with properties → the start of the properties. Consumers read an empty span as "no value". Without it `{project: p, ref}` would give `ref` the span `}` and a pin would replace the bracket |
| a node with a tag: `!reference [.base, image]`, `!custom x`, `!!str v` | non-core tag (`Tag::is_yaml_core_schema()` false; saphyr expands `!!` to the handle `tag:yaml.org,2002:`) → one `Node::Tagged`, its subtree is not emitted. Core tags (`!!str`, `!!seq`) are transparent: the node is a normal scalar/collection |
| `:` + TAB + a letter or `-` (`FOO:\tbar`, `image:\talpine:3.20`) is a `ScanError` ("':' must be followed by a valid YAML whitespace"), although YAML (a tab is `s-separate-in-line`) and GitLab (libyaml) accept it; the legacy scanner accepted it too. With `: \tx` the parser is fine (review H1; report upstream) | on exactly that error, the tab run just before the error marker is blanked (tab → space, 1 byte for 1 byte: every offset and char index is unchanged, no value changes) in a scan copy and the parse is retried; at most once per flagged tab, and within a budget of 64 MiB of re-parsed text (`RETRY_BUDGET`; each retry re-parses up to the next flagged tab), after which the parser's error is returned. Spans index the ORIGINAL text. Not forgiven, still `ScanError`: a tab as block indentation (`job:\n\timage: x`), shapes that stay invalid with a space (`a:\t- b`), and the other tab forms (`?\tx`, `-\t- x`). The error of the retried text is reported (its own line) |
| a lone `\r` is a line break for the parser but not for `LineIndex` (comment placement, multi-line checks, the property/comment skips): spans and comments go wrong | a file with a bare CR (`\r` not followed by `\n`) is `ScanError { line, msg: "bare CR line endings are not supported" }` (review L1); CRLF is fine |
| CRLF: `\r` is one char, excluded from spans; multi-document spans are file-global | none |

Shape as built (`pin_core::yaml`, feature `yaml`):
`scan(text, ScanOpts { mask_templates }) -> Result<Vec<Node>, ScanError>` with the existing
`plugin::ScanError { line: Option<usize> /* 1-based */, msg }` (no separate `YamlError`);
`Node::{Scalar(ScalarRef), Alias { path, id, span, parent }, Tagged { path, tag, parent }}`;
`ScalarRef { path, doc, line, span, style, value, anchor, parent, in_flow, templated }`:
`path: Vec<PathSeg>` is the value path from the document root (`PathSeg::{Key, Index, Complex}`; keys are
not nodes, a non-scalar or alias key is `Complex` and its subtree is skipped); `doc` the 0-based
document; `line` the 0-based line of `span.start` (`LineIndex::line_of`); `span` the **byte** range of
the token incl. quotes (properties excluded; block: content only, end trimmed; implicit null: empty
span, see the table); `style` `Plain|Single|Double|Block`; `value` decoded (from the masked text when
masking); `anchor` the id when the scalar defines one; `parent` the id of the enclosing collection
(ids from 1 in event order, 0 = the document is the scalar), which groups the keys of one mapping even
when a key such as `include:` repeats; `in_flow` whether the enclosing collection is (nested in) a flow
collection; `templated` as in the table. `Alias` and `Tagged` carry `parent` too. Plugins match path
patterns over `Vec<Node>` (`image`, `services[*].name`, `include[*].ref`, `dependencies[*].version`,
`**.image.{repository,tag,digest}`), so `scan` stays pure. Char→byte is one `Vec<usize>` per file, so
a span from the parser never needs `col()`; an impossible span is an internal `ScanError`, never a
panic (every marker lookup and scan is bounded; a test runs `scan` on every char-boundary prefix of the
sample texts, masked and unmasked).

A file that does not parse (after masking) is a per-file error: `ScanError { line, msg: "invalid YAML:
{parser info}" }`, which `run::pin_file` turns into `FileError::Parse` (`<path>:<line>: invalid YAML: …`)
with nothing written; no partial targets, no second hand-rolled discoverer (my call; revisit in DF1).
The `pin-ci` driver exited 1 on it and stopped at the first such file (printing the rows of the files before it, review L2) until M5d;
the toolkit records it under `plugins.<id>.errors`, exits 2 and continues with the other files (M5d, as built). Hand-rolled code stays only for the
fix-ups, template masking, trailing-comment detection, `requote` and the C5 shell tokenizer.

**Comment guard (review M2).** `edit::trailing_comment` knows lines, not YAML: in a multi-line flow
include `{project: g/p, ref: main, file: a\n  .yml}` the end of line 1 lies inside the plain scalar
`a .yml`, and the `  # main` comment would break the file. `yaml::inside_token(nodes, at)` tells whether a
byte lies strictly inside a scalar or alias token (a line break of a multi-line plain or quoted
scalar, also a quoted one's `\`-escaped break). The gitlab-ci discovery sets `PinTarget::comment_ok` on `Component` and
`IncludeRef` targets from it, and `policy::pinned` reports `skipped (no safe place for comment)` and
writes nothing for that target when a comment would be inserted and `comment_ok` is false (a `#`
already after the token means no comment is inserted, so no skip). The guard lives in the gitlab-ci
crate because `run`/`edit` never see node spans (`Plugin::Target` is opaque to the core); a plugin
that adds comments (helm?) calls `inside_token` itself. Not covered: mapping keys and the subtrees
of `Node::Tagged` (they are not nodes); a multi-line key or tagged scalar next to the target in a
flow mapping is not a case seen in CI files.

gitlab-ci matching (`discover.rs`, built in M5c-y): over the scalars with a non-empty span, paths
relative to the document root. `image` kind: `image` or `services` at the root or one key down (a job,
`default`, a hidden template), followed by nothing, `name`, an index, or an index and `name`.
`component` kind: exactly the root key `component`. `include` kind: a mapping at `include` or
`include[n]` (root only), grouped by `parent`, with a `project` and a `ref` scalar (first of each, any
order); the target is the `ref`, with `flow` taken from the scalar. A block scalar at a target path
is `skipped (block scalar)`. **A quoted or plain scalar whose text spans lines at a target path is
`skipped (multi-line scalar)`**: splicing it would drop a line break (and, for an include `ref`, lose
the `# ref` comment). Both are reported through `PinTarget::Unsupported`, whose range is cut at the
first line break so the row's `old` stays one line. Aliases, merge keys and `!reference` are not
targets. Behaviour change versus the old `discover.rs` (bugs it fixed, reviewed as snapshot diffs; R7,
R8, R9 in §9): `image: &img "ubuntu:24.04"` no longer yields a value containing `&img`, `image: *img`
and `!reference [...]` are no longer targets, `!!str node:20` is pinned in place (the tag stays), block children
under CRLF and under an anchored key are found, and the first key after a BOM is no longer lost. Also fixed (found by the review's differential against the old code; no fixture, no snapshot changed; R10 in §9): flow `image: {name: x}` is pinned (the old code made the whole flow text an "unparseable" target), `services: [a:1, {name: b:1, alias: x}]` is found, a value followed by `\t# comment` no longer includes the comment, and a multi-line flow include is found.

**Template masking as built (M8a, D140, D141; T22 review H1/M1).** Helm values are scanned with `mask_templates: true`. A `{{` inside a YAML comment opens no mask (per-line comment detection with quote tracking). A `"}}"` inside a template string stays a loud `ScanError`, documented here and not fixed. A masked-empty block value (`key: {{ x }}`) is `templated`. A block `digest:`/`sha:` null is filled at `ScalarRef::insert_at` (the byte after the key's `:`), never at the empty span. With masking, a values file whose masked text does not parse is parsed as written (Helm reads values files unrendered) and used when every `{{…}}` lies inside one scalar token; a scalar whose token overlaps a template is templated. In the masked parse a template that continues a value (a later line indented deeper than the value's key line, or between key and value, or on the line after an empty `key:`) makes the value templated; a template line at the key's indent or less is structure.

**As built (V1a, D281, D282):** `yaml::tree` (`yaml/tree.rs`) builds a span-preserving tree from the same parser events; its value scalars are scan's `ScalarRef`s, and scan is unchanged. A tagged node keeps its span and anchor; `*a` is `Tree::Alias { anchor }` and names the node that carries anchor `a` (`Doc::anchored`).

### 6.10 Moved references (M4b-3)

Owner Q1 (rounds 2–3), D80–D82. A reference is **moved** when it is pinned (an image `…@sha256:`, or a
component/include SHA with a usable version comment, D75) and its version now resolves to another id.
Today's gates (unparseable, templated host/reference, host gate, catalog-managed) run first, unchanged.

- **Class** (`pin_core::moved::MoveClass::of`): `exact` = `ver::docker::parse` gives ≥ 3 numeric release
  parts after an optional `v` (`1.2.3`, `v1.2.3`, `1.2.3-alpine`, `20.04.1`); also `V1.2.3` and a
  letters-only prefix ending in `-`/`_` before such a version (`release-1.2.3`, `release_1.2.3`; T13
  review L3). Everything else is `floating`: `3.20`, `v1`, `v1.2`, `latest`, no tag (an image), branches,
  `1.2.3+build`.
- **Action** = the first `[moved_tags] rules` entry whose regex matches the full reference (unanchored
  search), else the (family, class) setting; `--accept-moved` then turns `block` into `warn`. Full
  reference: images `ImageRef::canonical()` = `{host or docker.io}/{api repo}:{effective tag}`;
  components `{host}/{project}/{name}@{version}`; includes `{primary}/{project}@{ref}`; charts (M7) `oci://{host}/{repo}:{version}` (`ChartRef::canonical`, `+` kept), family image, class from the version core before `+`.
- **Defaults**, one constant each in `pin_core::moved`: `DEFAULT_GIT_EXACT = Block`,
  `DEFAULT_IMAGE_EXACT = Warn`, `DEFAULT_FLOATING = Quiet`.
- **Transport** (`report::Notice` on `Finding` and `Row`, `#[serde(skip)]`): `block` → `Err(reason)` →
  `unresolved`; `warn` → `pinned` + reason + `Notice::Warn` (stderr `pin-toolkit: warning: {file}:{line}:
  {reason}`); `quiet` → `pinned` + reason + `Notice::Quiet` (the human row hides the reason, JSON keeps it,
  `-v` prints `pin-toolkit: note: {file}:{line}: {reason}`). stderr order: notes, per-file errors, warnings
  (`moved_lines` in `crates/pin-toolkit/src/lib.rs`). No new status, JSON key or exit code.

| Ref | Mode | Requests | Row | Written |
|---|---|---|---|---|
| pinned, resolve = pinned | any | resolve | `ok` | — |
| moved, action `block` | pin, `--check`, `--update` (with or without a bump, D82) | resolve | `unresolved (tag moved: V was O, now N — possible supply-chain attack; verify it, then re-run with --accept-moved)` | nothing |
| moved, action `warn` | same | resolve | `pinned (tag moved: V was O, now N; re-pinned (SRC))` + a warning | token → new id |
| moved, action `quiet` | same | resolve | `pinned` (reason in JSON, `-v` note) | token → new id |
| git moved, action `block`, `--update` picks t ≠ V | update | resolve, list (+ releases, §6.8) | the `block` row: `unresolved (tag moved: V was O, now N — possible supply-chain attack; …)` (D82) | nothing |
| git moved, action `warn`/`quiet` (or `block` with `--accept-moved`), `--update` picks t ≠ V | update | resolve, list (+ releases, §6.8) | `updated (tag moved: V was O, now N; updated to t)`, notice Warn (Quiet iff the action is `quiet`) | SHA(t), comment → t |
| git moved, release-age `Blocked` | update | resolve, list | the moved row of the action | as that row |
| git unmoved, release-age `Blocked` | update | resolve, list | `skipped (release age …)` | — |
| image pinned and moved, `--update` | update | resolve only (pinned images are never bumped) | the moved row of the action | as that row |
| comment-derived version not found | any | resolve | `unresolved ({client text} — the comment "# v" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line)` (D85) | — |

`SRC` ∈ {`moved_tags.git_exact = …`, `moved_tags.image_exact = …`, `moved_tags.floating = …`,
`moved_tags.rules[i]`, `--accept-moved`}; `O`, `N` = `moved::short_id` (12 hex, `sha256:` kept); `V` =
the version (`latest` for an untagged image). The prefix `tag moved: ` (`moved::MOVED_PREFIX`) is the
machine-readable marker. Code: `crates/pin-core/src/moved.rs`, `oci/decide.rs` (`ImageDecision::Repin`),
`crates/pin-gitlab-ci/src/policy.rs` (`decide_ref` takes `&MovedPolicy` and the full-ref prefix);
tests `crates/pin-toolkit/tests/moved_tags.rs` end to end.

## 7. Configuration

### 7.1 Layers and precedence

`built-in defaults < global ($XDG_CONFIG_HOME or ~/.config)/pin-toolkit/config.toml, also on macOS < repo .pin-toolkit.toml (git root, or --config / PIN_TOOLKIT_CONFIG) < env PIN_TOOLKIT_* < CLI`

Format is TOML. A `version = 1` key is required. Unknown keys are errors, which catches typos.
Merge rules are per type and stated once, in the registry (`pin_core::keys::KEYS`, column Merge of the
README [Settings reference](../../../README.md#settings-reference); K, D100): scalars take the higher layer;
`hosts`, `plugins.<id>.files`, `plugins.gitlab-ci.gitlab-hosts`, `plugins.helm.aliases` and `moved-tags.rules`
are **replaced** whole by the higher layer; `plugins.<id>.ignore` lists **concatenate**;
`plugins.gitlab-ci.image-paths` concatenates without duplicates; `trusted-registries` and `pin.rules` concatenate; `pin.own` is replaced. (`plugins.<id>.kinds` merged per key until M-C removed it.) (Before
K this sentence said "tables deep-merge", which was wrong for `hosts` and the helm aliases.) `--no-config` skips
the global and repo files.

Smaller config first (D35): M5d implements `defaults < repo < env < CLI` with the full repo schema
below; M5e' (done) inserted the global layer, `[hosts]` and `config show --origin`. The security rule (§7.3)
holds from M5d: a global-only key in a repo file is exit 2, and without a global layer tokens come
from env only, to the primary host (D31); `CI_JOB_TOKEN` only to `CI_SERVER_HOST` (D37).

```toml
version = 1
[pin]               # K (D102): the former [update] and [release_age] keys; pinning is the default
update = false                  # = --update / --no-update
update-major = false            # = --update-major / --no-update-major
min-age-days = 0                # = --min-age-days
release-age-unknown = "allow"   # "allow" | "block"
release-age-releases = true     # M4b-3, D83: GitLab Releases API dates under the guard
release-age-undated = "unknown" # M4b-3, D84: "unknown" | "commit-date"
style = "digest"                # M-C (D185): "digest" | "off" (leave references as written); = --pin STYLE
own = ["registry.example.com/acme"]   # M-C (D202): registries/projects that count as own (whose); repo file only, never trusted
[[pin.rules]]       # M-C (D186–D188): selector (what, where, whose) + settings; any number, strongest layer/selector wins
whose = "third-party"
update = false
[moved-tags]        # M4b-3, D80/D81 (§6.10); repo, env, CLI only
git-exact = "block"
image-exact = "warn"
floating = "quiet"
rules = [{ match = '^docker\.io/library/', action = "quiet" }]   # ordered, first match wins
[walk]              # DF1, D63; also allowed in the global file
gitignore = true    # false: also walk git-ignored files (= --no-gitignore, PIN_TOOLKIT_GITIGNORE=false)
[plugins.gitlab-ci]
run = true          # runtime toggle (O1); a plugin not in the build is never run
image-paths = []    # DF1, D65: more image-valued keys to pin, e.g. ["spec.inputs.image.default"]; repo file only (+ --image-path)
ignore = ["registry.example.com/legacy/*"]   # refs never touched (concatenated across layers)
files = [".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"]
gitlab-hosts = ["gitlab.com", "gitlab.example.com"]  # hosts to resolve (not [hosts]); others → skipped (host not enabled). Tokens only if bound globally (§7.3)
[plugins.helm]
run = true
aliases = { stable = "https://charts.helm.sh/stable" }   # name → URL only (https, http or oci), never credentials
values = { tag-digest = true }   # M8a (D142): repo layer only; false → maps without a digest key are skipped (no digest key)
# The helm `helmfile` option table stays removed until M8c (owner O8, D120); §4 H3/H4 keep their meaning.
# M-C: `plugins.<id>.kinds` is removed (D159): use [[pin.rules]] with what = "<plugin>:<kind>" and style = "off".
```

The global file (§7.2, M-C) gains `trusted-registries = ["ghcr.io/acme"]`, `trust-gitlab-registry = false`, `own-path-api = false` (also allowed in the repo file) and, per `kind = "gitlab"` host, `[hosts."h"]` keys `registry`, `remote-reads`, `remote-read-paths` (`token-env` is optional for that kind).

**As built (M5d, T-D4–T-D7):**
- One precedence function, `Effective::fold(&[Layer])`; repo, env and CLI each produce a `Layer`. Scalars:
  last set wins; `files` and `gitlab-hosts` are replaced; `ignore` concatenates (`kinds` merged per key until M-C removed it).
- Repo file = `--no-config` ? none : `--config` (must exist) : `PIN_TOOLKIT_CONFIG` (must exist) :
  `<git root>/.pin-toolkit.toml` if it exists; `config file not found: {path}`, an unreadable file
  `{path}: {io error}`. Messages name the file relative to the cwd (review-2 N1).
- Repo parsing: a `toml::Table` pre-pass (global-only keys, then `version`, then plugin ids) before the
  typed parse with `deny_unknown_fields`. Tables of known but unbuilt plugins are validated too. The
  `files` globs of **every** plugin table are validated (review-2 L2). Rejected (exit 2): the global-only
  keys `hosts` and `concurrency`, unknown keys, plugin ids or kinds, wrong types, `version` missing or
  ≠ 1, invalid globs, a `gitlab-hosts` entry that is not a plain host (§7.3), a helm `aliases` URL with
  userinfo (`plugins.helm.aliases.{name}: a repository URL must not contain credentials`, PR-L14). There
  is no `gitlab-host` key, so a repo cannot set the primary host.
- Env: `PIN_TOOLKIT_{UPDATE, UPDATE_MAJOR, MIN_AGE_DAYS, RELEASE_AGE_UNKNOWN, CONCURRENCY, JSON, ONLY, SKIP,
  GITLAB_HOST, CONFIG}`. Booleans `1/0, true/false, yes/no, on/off`, `allow`/`block`, both
  case-insensitive; lists comma-separated (trimmed, empty items dropped, an empty list is unset); an
  empty value is unset. A bad value of a known variable → exit 2 (`{VAR}: expected a boolean (…), got
  "{v}"`, `{VAR}: expected a number, got "{v}"`, `{VAR}: expected allow or block, got "{v}"`,
  ``PIN_TOOLKIT_GITLAB_HOST: invalid GitLab host `{h}` ``). Any other `PIN_TOOLKIT_*` variable → one
  stderr warning `pin-toolkit: ignoring unknown environment variable {VAR}` each (sorted), exit
  unaffected (main, PR-M3: GitLab exports every CI/CD variable to the job).
- `PIN_TOOLKIT_ONLY`/`PIN_TOOLKIT_SKIP` are ignored with a plugin subcommand or alias (main, PR-L6, T-D28);
  in all-plugins mode an unknown id → exit 2 and `PIN_TOOLKIT_ONLY=<unbuilt>` → `plugin <p> not in this
  build`, exit 2.

**As built (M5e', M1–M7, 736c418 … 12e39d8):**
- Global file = `$XDG_CONFIG_HOME/pin-toolkit/config.toml` (only when `XDG_CONFIG_HOME` is a
  non-empty absolute path) else `$HOME/.config/pin-toolkit/config.toml` (same on macOS); neither set
  = no layer; a missing file = no layer; unreadable/invalid → exit 2 naming the path cwd-relative (M1).
- `Effective::fold` takes five layers, `defaults < global < repo < env < CLI`; the global schema is
  `version = 1` (required) + `json` + `concurrency` + `[hosts]` with `deny_unknown_fields`; a binding
  is `gitlab {token-env, ca-file?}` | `helm-repo {username-env, password-env}` | `oci {ca-file}`; host keys
  validated by `valid_gitlab_host` (M1). `--no-config` skips global **and** repo; `--config`/
  `PIN_TOOLKIT_CONFIG` replace only the repo path (M1, M2).
- pin-core `GitlabEnv` gains `bound` (host → token value, filled from `[hosts]` `gitlab` bindings
  whose named variable is non-empty; `Debug` redacts) and `global_config`; `auth_for` =
  `GITLAB_TOKEN`→primary, `CI_JOB_TOKEN`→`CI_SERVER_HOST`, then a non-empty binding →
  `PRIVATE-TOKEN`, else anonymous; a binding never adds the host to the resolve set (M3, M4).
- `GITLAB_URI` in the primary chain (D48): `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` >
  `GITLAB_URI` > `CI_SERVER_HOST` > `gitlab.com`; URL → `host[:port]`, `@` rejected, invalid → exit 2
  even with `--gitlab-host`, never carries `CI_JOB_TOKEN` (M3, M4).
- D45 composed in `Ctx::gitlab_resolve` (M3); the global config path is passed even with
  `--no-config` (M4).
- `config show [--origin]` (M5, M6): config-file paths (or `none`), scalars, plugin tables (defaults
  for compiled-in plugins, set keys of unbuilt tables), `[hosts]`; per-line origin = the highest
  layer that sets the value, else `default`; `ignore` shows all contributing layers in layer order
  (lowest first) joined by `+`; `gitlab-host` shows `# env` when from `GITLAB_URI`/
  `CI_SERVER_HOST`; environment-variable names only, never values; `--only`/`--skip` exit 2 with it.
- M7 (plan): N1 `Selection: Default` dropped, N2 `allow(dead_code)` narrowed (1426f39 … f632119).
- An explicit file uses its own project's config (M-P, D161, P §5.4): `pin-toolkit ../b/x.yml` pins with b's `.pin-toolkit.toml` and globs, wherever the run starts (before M-P: the cwd repository's config, M8 README note).
- Defaults module (M-D, D156–D160; PT-D1): `crates/pin-toolkit/src/defaults.rs` holds the typed views `JSON`, `GITIGNORE`, `CONCURRENCY`, `VERBOSITY` and `HELM_VALUES_TAG_DIGEST`, each equal to its `pin_core::keys` row (`views_equal_registry`), and `PLUGINS` (`id`, `run`, `files`; `plugin(id)`). `config show` and the README defaults block (`<!-- defaults:begin -->`, equal to `config show` in a fresh repository with an empty env) read the same values; plugin crates contribute no default files (D158). `GITLAB_HOST` has no view (pin-core reads `keys::DEFAULT_GITLAB_HOST`); `PIN`, `MOVED_*` and the `Default` impls wait for M-C (D159).

**As built (DF1 fix batch 1, D62–D66):**
- Global schema: `version = 1` + `json` + `concurrency` + `[walk]` + `[hosts]` (the README and the HM
  module doc name `json`, `concurrency`, `walk` and `[hosts]`). `concurrency` defaults to **4** (D64)
  and stays global-only.
- `[walk] gitignore` (bool, default `true`, D63) in the global **and** the repo file;
  `WalkTable` is `deny_unknown_fields`. `Layer.gitignore: Option<bool>`, `Effective.gitignore: bool`.
  `config show` prints `walk.gitignore = true  # default` next to `concurrency` (origin comments as
  usual, e.g. `# cli` for `--no-gitignore`).
- `[plugins.gitlab-ci] image-paths` (list of dot paths, default `[]`, D65): repo file only (not in the
  global schema), concatenated with `--image-path` and de-duplicated; each path is validated at load
  (`plugins.gitlab-ci.image-paths: {error}`, exit 2). `config show` prints
  `plugins.gitlab-ci.image-paths = []  # default`.
- No `walk.root` key: the repo-root walk is `--repo-root` only (D62, §14.1).
- Env list, complete: `PIN_TOOLKIT_{UPDATE, UPDATE_MAJOR, MIN_AGE_DAYS, RELEASE_AGE_UNKNOWN, CONCURRENCY,
  JSON, ONLY, SKIP, GITLAB_HOST, CONFIG, GITIGNORE, DEBUG}`. `GITIGNORE` and `DEBUG` are booleans with
  the existing parser (a bad value → exit 2) and are known names, so they raise no unknown-variable
  warning. `PIN_TOOLKIT_DEBUG` is not a `Layer` field and has no config-file key (D66).
- Paths, said explicitly: the repo config file and the `files` globs are relative to the **git
  root**; report and error paths are relative to the **cwd** (D62); `ignore` patterns match
  references, not paths.

**As built (M4b-3, D80–D84):**
- Repo file: `[moved_tags] git_exact | image_exact | floating = "block"|"warn"|"quiet"`, `rules = [{ match =
  '<regex>', action = "…" }]` (`deny_unknown_fields`, both rule keys required; an invalid regex → exit 2
  ``{path}: moved_tags.rules[i].match: invalid regex `p`: {reason}`` (the last line of the regex
  error, final review N3), checked with `MovedPolicy::compile`);
  `[release_age] releases = true|false`, `undated = "unknown"|"commit-date"`. The global file rejects
  `moved_tags` (an unknown key, like `update`/`release_age`). `Layer` gains `moved_git_exact`,
  `moved_image_exact`, `moved_floating`, `moved_rules` (replaced by a higher layer), `accept_moved`,
  `releases`, `undated`, `verbosity`; `Effective` gains `moved: MovedSpec` (folded over
  `MovedSpec::default()`, i.e. the `pin_core::moved` constants) and `verbose`; `update` folds `releases`/
  `undated` over `UpdatePolicy::default()`. `lib.rs` compiles the spec once (`Ctx::with_moved`).
- Env (added to the complete list): `PIN_TOOLKIT_MOVED_{GIT_EXACT, IMAGE_EXACT, FLOATING}` (`block`/`warn`/
  `quiet`, case-insensitive; `{VAR}: expected block, warn or quiet, got "{v}"`),
  `PIN_TOOLKIT_RELEASE_AGE_RELEASES` (boolean), `PIN_TOOLKIT_RELEASE_AGE_UNDATED` (`{VAR}: expected unknown or
  commit-date, got "{v}"`), `PIN_TOOLKIT_VERBOSITY` (`default`/`verbose`; `{VAR}: expected default or verbose,
  got "{v}"`). No `PIN_TOOLKIT_ACCEPT_MOVED` (D81): it stays an unknown variable (a warning).
- Weakening is named (final review L1, `config::guard_weakened`): every run (not `config show`/`plugins`)
  prints, first on stderr, `pin-toolkit: warning: {VAR}={v} weakens the moved-tag guard (default {d})` for
  each `PIN_TOOLKIT_MOVED_*` set weaker than its default (`block` > `warn` > `quiet`,
  `MoveAction::weaker_than`), then `pin-toolkit: warning: --accept-moved weakens the moved-tag guard for this
  run (block → warn)`. The repository file stays silent (reviewed with the code). Never on stdout or in JSON.
- CLI: `--accept-moved` and `-v`/`--verbose` (presence-only, global; `-V` stays the version). Verbosity is
  a subset of the projects-policy design's levels (`default`, `verbose`); no repo or global key.
- `config show`: after `release-age.unknown` the lines `release-age.releases`, `release-age.undated`,
  `moved-tags.git-exact`, `moved-tags.image-exact`, `moved-tags.floating`, `moved-tags.rules` (a TOML inline
  array as `toml::Value` renders it, e.g. `[{ action = "warn", match = '^docker\.io/library/' }]`),
  `moved-tags.accept`; after `json` the line `verbosity`. Defaults `true`, `unknown`, `block`, `warn`,
  `quiet`, `[]`, `false`, `default`.

**As built (K, config consolidation; plan `docs/plans/k-config-consolidation.md`, D100–D131):**
- One registry, `pin_core::keys::KEYS` (D100–D102): per key its kebab-case name, env variable, flags, kind
  with bounds or values, default, layers (G global, R repo, E env, C CLI), security class (C credential
  binding, T trust, L leak-capable, P supply-chain guard, R resource cap), merge rule, `config show` mode and
  a one-line doc. The known env names, the repository file's global-only list, `--help`, `config show`, the
  schema metadata, the README tables and the HM nix check derive from it, each with a drift test; defaults
  printed elsewhere (the runtime fold via `config show`, README `# default` lines, HM option texts) are
  compared by `defaults_match_registry` (D130).
- Renamed without compatibility layer or hints (owner O2/O7): `[update] enabled|major` and `[release_age]
  min_days|unknown|releases|undated` → `[pin] update`, `update-major`, `min-age-days`, `release-age-unknown`,
  `release-age-releases`, `release-age-undated`; `[moved_tags] git_exact|image_exact|floating|rules` →
  `[moved-tags] git-exact|image-exact|floating|rules`; `PIN_TOOLKIT_MOVED_*` → `PIN_TOOLKIT_MOVED_TAGS_*`. An old
  file key is an unknown field (exit 2); an old env name gets the unknown-variable warning. The helm `values`
  and `helmfile` tables are gone (O8, D120). `tests/key_names.rs` guards against old names in production
  sources, `nix/*.nix` and README.md (D122). Two more behaviour changes: a helm alias URL with a query, a
  fragment or a scheme other than `https`, `http` or `oci` now exits 2 (D108), and a repository file that
  sets `json` gets the global-only message (exit 2 before as well, as an unknown field; plan review L4).
- New keys: global-only `gitlab-host` (O4, D109) and seven `[limits]` network knobs `http-timeout-secs`,
  `helper-timeout-secs`, `retry-attempts`, `retry-base-ms`, `retry-cap-ms`, `retry-budget-secs`,
  `retry-after-max-secs` (O5, D110, D111; env variables, no flags). Global-only keys: `concurrency`,
  `gitlab-host`, `hosts`, `json`, `limits`. Bool flags come in pairs `--x`/`--no-x`, last wins (D113).
- Parsing (O6/O9, D104–D106): env bools `true`, `false`, `1`, `0` in any case; enums exact lowercase;
  integers through one bounded validator on every layer (numeric flags too); `concurrency` 1..=256. `*-env`
  values are variable names (grammar, at most 64 characters, no secret prefix) and never a job-scoped CI
  secret (D127). Control characters are rejected in keys and string values of both files (D126).
- Messages name keys, never values (D125); TOML syntax errors of every config file are
  `{message} at line L, column C` without the source line (D124).
- `config check [--global|--repo] FILE` (offline, default `--repo`, prints `{file}: ok`, the run's parse
  functions and messages; D114) and `config schema [--global|--repo]` (D115, D116; committed at
  `crates/pin-toolkit/schemas/{global,repo}.schema.json`, drift-tested); both reject `--only`/`--skip`.
- `config show` is TOML (D117): quoted values and host segments
  (`hosts."gitlab.example.com".kind = "gitlab"`), meta lines as comments (`# config.repo-file = …`,
  `# moved-tags.accept = false`, `# verbosity = "default"`).
- `--help` lines come from the registry (`--response-mib` says `default 32`) and end with the security
  notice (D112, D123); README `## Security` lists what leaves the machine, to whom, and what limits it.
- In a CI job (`CI_SERVER_HOST` set) the global file's `gitlab-host` is ignored, with one warning naming both
  hosts when they differ (D109, security review M1).
- Weakening warnings (D128; they replace the M4b-3 text above): every run prints on stderr (never on stdout
  or in JSON) one `pin-toolkit: warning: {VAR or --flag} weakens {key} below the defaults and config files`
  per guard key (class P with an env or CLI layer: `pin.min-age-days`, `pin.release-age-unknown`,
  `pin.release-age-undated`, `moved-tags.git-exact`, `moved-tags.image-exact`, `moved-tags.floating`,
  `moved-tags.accept`; and `pin.release-age-releases`, class L, marked `guard` in the registry) whose winning
  env or CLI value is weaker than the value of the defaults and files.
- `--no-config`, `--config` or `PIN_TOOLKIT_CONFIG` bypassing an existing `.pin-toolkit.toml`: one stderr warning
  naming the source, the file and the guard keys the replacement (or no file) sets weaker (D131).
- `--only` naming a plugin with `run = false`: one stderr note, exit unchanged (D129).
- HM module: typed, closed options for the global set; `config check --global` at build time (D119);
  `hmMismatches` (the `hm-module` flake check) compares it with the committed global schema: names, integer
  bounds, `*-env` length and secret prefixes, host kinds, `ca-file`, and the `gitlab-host` `pattern` and secret
  prefixes over fixed samples (K final review N3; the schema's `gitlab-host` carries both).

**As built (M-C, D183–D214; plan `docs/plans/m-c-policy-trust.md`; P §8, §9.9, §9.11, §11):**
- `[pin] style = "digest" | "off"` (D185; `Style` is `non_exhaustive`; `version` is an unknown value, exit 2) and `[[pin.rules]]` (D186) in the repository file; `--pin [SELECTOR=]STYLE` on the command line (D199: a plain `String` argument parsed in `cli::layer`; every error is the fixed text `--pin expects [SELECTOR=]STYLE (tokens …)`, exit 2, the value never echoed, as for `--trusted-registry`; clap never prints a `--pin` or `--trusted-registry` value). A rule has at least one selector — `what` (a plugin or `plugin:kind`), `where` (`literal`, `variable`, `variable-part`; every reference is `literal` in this build; `input-default` and `recipe` are reserved, exit 2) and `whose` (`own`, `third-party`) — and at least one setting (`style` and the six scalars `update`, `update-major`, `min-age-days`, `release-age-unknown`, `release-age-releases`, `release-age-undated`); else exit 2.
- Precedence (D187): every matching rule applies, the weakest first, the last setter of each setting wins; the key is (layer rank, selector count, kind over plugin, index) with ranks defaults 0, repo 1, env 2, CLI 3 (M-G inserts group layers). A layer's selector-less values (`[pin]` keys, `PIN_TOOLKIT_UPDATE`, `--update`) count as a rule without selectors of that layer. Labels (D188, amended T40 M2): `defaults`, `pin in repo`, `pin.rules[{i}] in repo` (`i` = the rule's 0-based index in its file as written, as in the parse errors), `--pin {arg}`. `config show` prints `pin.style`, the six scalars, `pin.own`, `pin.rules` (ONE inline array in precedence order, with `--origin` one origin per element, `repo pin.rules[{i}]`; D200); `trusted-registries`, `trust-gitlab-registry`, `own-path-api` after `# verbosity` (D201); `# remote-read-hosts` as a derived comment (D206).
- Removed with no alias or hint (D159, K's rule): `plugins.<id>.kinds` (all three plugin tables), `--kind`, the registry row `plugins.<id>.kinds.<kind>` and `KindSpec::default_on`; every kind is on until a rule switches it off (D186, P §8.5 `kind_off`: a kind that is off for every reference is not scanned and has no rows, as a disabled kind; `pin-toolkit plugins` prints `off — …`). An off rule for a subset (`whose`/`where`) gives `skipped (pinning off by {label})` rows, never failing `--check` (D208); discovery-time skips keep their own reason (N4). No policy default is hidden in pin-core any more (D189, D198): `UpdatePolicy`, `AgePolicy`, `Undated`, `MovedSpec` and `MovedPolicy` have no `Default`; the defaults are `defaults::PIN`, `defaults::RULES` and friends.
- Guards (D210, revised by T38 M1; extends D177): a nested project's rules weaker than the start project's value are named on stderr per cell of the selector grid, naming the nested source (`pin.rules[{i}]`, else `its config`) and the key, never a value; the start project's rules never warn. The first-class guard keys of M-P (`GUARD_CHECKS`, `pin.update-major`) plus `style = "off"` count.
- New global/trust keys (class T, L in the registry; D202, D204): `trusted-registries` (G E C: `PIN_TOOLKIT_TRUSTED_REGISTRIES` comma list, `--trusted-registry`, concatenated), `trust-gitlab-registry` (G E, no flag), `own-path-api` (G R E C, `--own-path-api`/`--no-own-path-api`), `pin.own` (R), `[hosts."h"]` `registry` (`Kind::RegistryHost`, D212), `remote-reads`, `remote-read-paths` (D203, D206; `kind = "gitlab"` only; `token-env` optional there; `h` and `h:443` are one key, D211). The Home Manager module and `nix/checks.nix` carry each; `config schema` is regenerated. Errors name key, index and expected form, never the value; the public message names the matched `PUBLIC_REGISTRIES` entry (D202).
- `PIN_TOOLKIT_TRUSTED_REGISTRIES`, `PIN_TOOLKIT_OWN_PATH_API` and `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY` are CI/CD-variable reachable (a repository's `.gitlab-ci.yml` `variables:`), by design: the repository owns its pipeline; the global-only rule concerns the committed file.

**As built (M-O, D215, D229–D231; P §10.1):**
- `verbosity` (registry row 33): `Enum(quiet, default, verbose)`, layers `G E C`, env `PIN_TOOLKIT_VERBOSITY` (`debug` is rejected there: `PIN_TOOLKIT_VERBOSITY: expected quiet, default or verbose`, no value echoed), flags `--verbose`/`-v` and `--quiet`/`-q` (clap `conflicts_with`; exit 2), a global-file key (a repository `verbosity` is the global-only error; `config check --global` accepts it). `config show` prints it as a value line (`verbosity = "quiet"  # env`), no longer as a `# verbosity` comment. The level is `Effective::level()`: `--debug`/`PIN_TOOLKIT_DEBUG` overrides the rest (`debug`, PD26).
- `summary`: `Bool`, default `true`, layers `G E C`, env `PIN_TOOLKIT_SUMMARY`, flags `--summary`/`--no-summary` (the last wins), after `verbosity` in `config show` (D230, `defaults::SUMMARY`).
- `PIN_TOOLKIT_DEBUG` is parsed once into `Layer.debug`/`Effective.debug` (D231; closes the m5 N3 carry-over). Schema (`global.schema.json`), the Home-Manager option and the README tables carry both keys. This replaces the K-era statement that verbosity has no repo or global key.

### 7.2 Where settings may live

Where each key may live (layers G/R/E/C), with its env variable, flags, default, bounds, merge rule and
security class, is stated once, in the registry `pin_core::keys::KEYS`, and rendered as the README
[Settings reference](../../../README.md#settings-reference), which a test compares with the registry (K;
config review M10: the table that stood here restated defaults and bounds by hand). In short: `[pin]`,
`[moved-tags]` and `[plugins.<id>]` are repository settings (the global file rejects them as unknown keys);
`concurrency`, `json`, `gitlab-host`, `[limits]` and `[hosts]` are global-only (a repository file that sets
them exits 2); `walk.gitignore` may be in both; env variables and flags follow the registry. Secrets are
never in a config file: they come from env and the files of the registry credential-tier table (§7.3 as
built, D67: T1 env, T2 `$REGISTRY_AUTH_FILE`, `$DOCKER_CONFIG/config.json`, T3 containers `auth.json`,
`~/.docker/config.json`) plus the credential helpers they name (D68); `$HELM_REGISTRY_CONFIG`,
`$HELM_REPOSITORY_CONFIG`.

**As built (reg-tags-cap, D79):** the `[limits]` table is global-only, with the same layering as `concurrency`
(global < env < CLI, per key). Bounds are checked where each source is read; an out-of-range or non-numeric value
is exit 2 and names the key as given. `config show` prints the three keys with their origin.

**RTFACT-18971 workaround (reg-tags-cap):** `RegistryClient::list_tags` rebuilds a `Link` whose path differs from the requested
tags/list path (Artifactory virtual repos drop the repo-key prefix) on our own path, with the link's `last` and `n`. Only after the
same-origin check (D71), only with `last`; same-path and cross-origin links are unchanged.

**As built (M5d):** `concurrency` in a repo file is exit 2 with the global-only message, like `[hosts]`
(``{path}: `{key}` is a global-only key; it is not allowed in a repository config``). The output format,
`--dry-run`/`--check` and `only`/`skip` have no repo key.

**As built (DF1 fix batch 1):** `walk.gitignore`: global ✓, repo ✓, env/CLI ✓ (`PIN_TOOLKIT_GITIGNORE`,
`--no-gitignore`). `plugins.gitlab-ci.image-paths`: repo ✓ (not in the global schema), CLI
`--image-path`. `--repo-root`: CLI only. `--debug`: env/CLI only (`PIN_TOOLKIT_DEBUG`), never a file key.

### 7.3 Security rule: credentials bind to hosts only in global config or env

A token is sent only to a host that the user, global config, env or CLI bound it to. Today
`GITLAB_TOKEN` goes to `--gitlab-host`. If a cloned repo's `.pin-toolkit.toml` could set that host,
the repo could exfiltrate the token. So a repo file may *reference* a host (component hosts,
helm aliases): references to an unbound host resolve **anonymously**, and if that fails the
reference is `unresolved (<host>: not trusted for credentials — bind it in ~/.config/pin-toolkit/config.toml)`.
`CI_JOB_TOKEN` is bound to `CI_SERVER_HOST` only (M5d, pulled from F3). Today it would also be sent to the default
gitlab.com. The HM-generated config sits in the world-readable `/nix/store`, so it holds env var
*names* only, never secrets.

**Which host gets `GITLAB_TOKEN` (D31, my call, from builder check).** `GITLAB_TOKEN` is sent only
to the single *primary* GitLab host: `--gitlab-host`, else `CI_SERVER_HOST`, else `gitlab.com`.
Every other host in `plugins.gitlab-ci.gitlab-hosts` resolves anonymously unless a global `[hosts]`
entry binds a token env var to it. `gitlab-hosts` only decides *which* hosts are resolved; it never
grants credentials. `[hosts]` shape (global file only; the builder may extend it, not loosen it):

```toml
[hosts."gitlab.example.com"]
kind = "gitlab"
token-env = "GITLAB_EXAMPLE_TOKEN"     # env var NAME, sent as PRIVATE-TOKEN
ca-file = "/etc/ssl/certs/corp-ca.pem"  # optional: private CA of this GitLab host (F3 review M; §8.4)
[hosts."charts.example.com"]
kind = "helm-repo"
username-env = "CHARTS_USER"
password-env = "CHARTS_PASSWORD"
[hosts."registry.example.com"]
kind = "oci"
ca-file = "/etc/ssl/certs/corp-ca.pem"  # private CA (F3; §8.4)
```

**As built (M5d, D31/D37 implemented, 3607bc7):** pin-core `GitlabEnv { primary, hosts, gitlab_token,
ci_job_token, ci_server_host }`; primary = `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` > `CI_SERVER_HOST` >
`gitlab.com` (T-D12); resolve set = {primary} ∪ `plugins.gitlab-ci.gitlab-hosts` (`CI_SERVER_HOST` is not
added implicitly); `GitlabEnv::auth_for(host)`: `PRIVATE-TOKEN` (`GITLAB_TOKEN`) only to the primary,
else `JOB-TOKEN` (`CI_JOB_TOKEN`) only to `CI_SERVER_HOST`, else anonymous. Token-holding types have a
redacting `Debug` (T-D29). Host values (`--gitlab-host`, `PIN_TOOLKIT_GITLAB_HOST`, `gitlab-hosts`, and a
non-empty `CI_SERVER_HOST`) must satisfy `pin_core::run::valid_gitlab_host`: `name[:port]`, `name` =
dot-separated labels of `[A-Za-z0-9-]` (no empty label, none starting or ending with `-`), port 1..=65535;
else exit 2 before any request (review-2 L6: `gitlab.com@evil.example` would send the token to
`evil.example`). `CI_SERVER_HOST` is checked by `GitlabEnv::from_vars` (it returns
``Err("CI_SERVER_HOST: invalid GitLab host `{h}`")``; the toolkit makes it a fatal error, never a fallback
to `gitlab.com`), because it is the default primary and the job token's host (M5d final review M1, N5). **Deferred to M5e' (T-D30, main, PR-M6 option b):** the `unresolved (<host>:
not trusted for credentials — bind it in …)` message. In M5d a non-primary `gitlab-hosts` host that is
not `CI_SERVER_HOST` resolves anonymously, and a failure keeps the plain `unresolved (…)` reason. Wiremock
tests: pin-core `gitlab_hosts.rs`, pin-toolkit `credentials.rs`.

**As built (M5e', M3–M4):** `GitlabEnv` gains `bound` (host → token value) and `global_config` (the
global path, set even with `--no-config`); `auth_for` is `GITLAB_TOKEN`→primary,
`CI_JOB_TOKEN`→`CI_SERVER_HOST`, then a non-empty binding → `PRIVATE-TOKEN`, else anonymous — env
tokens win over bindings, and a binding grants a credential, not a lookup (the host is not added to
the resolve set). D45 is composed in pin-core `Ctx::gitlab_resolve`: a client error on a host with
no credential (env token or non-empty binding) → `unresolved (<host>: not trusted for credentials — bind it in
<path>)` (as built, every error kind — see the D45 row); `gitlab: no client for <host>` and
construction errors keep their texts. `GITLAB_URI` (D48) joins the primary chain below
`PIN_TOOLKIT_GITLAB_HOST`; the value is reduced to `host[:port]`, `@` is rejected, an invalid value
is fatal even with `--gitlab-host`, and it never carries `CI_JOB_TOKEN` (D37). `helm-repo`
bindings are validated and shown by `config show` but not consumed yet (M8b); the `oci` `ca-file` is consumed
since F3 (§8.4 as built, D74), and so is the optional `gitlab` `ca-file` (F3 review M). Tests:
pin-toolkit `credentials.rs` (extended), pin-core `gitlab_hosts.rs`.

**As built (DF1 fix batch 1, D66–D72; design `.superpowers/sdd/2026-11-12-df1-fixes/design.md` §3a, §5,
§6, §8).** Trust model: argv, the env, `HOME`, the files the env names and binaries in absolute PATH
directories are trusted; repository content (CI files, component defaults, `.pin-toolkit.toml`, the
cwd) is not; registry, token and GitLab servers may be hostile.

*Registry credential tiers (D67, owner rule: more specific wins, explicit beats implicit).* The lookup
key is `(host, repository)`: `host` = `canonical_host` of the image host with its port
(`index.docker.io`, `registry-1.docker.io` → `docker.io`), `repository` = the API repository
(`library/alpine` for Hub official images).

| tier | source (in order) | condition |
|---|---|---|
| T1 per-host explicit env | `GITHUB_TOKEN` → ghcr.io (Bearer); `DOCKERHUB_USER`+`DOCKERHUB_TOKEN` → docker.io (Basic) | non-empty |
| T2 explicitly named files | 1. `$REGISTRY_AUTH_FILE` 2. `$DOCKER_CONFIG/config.json` | variable set, non-empty, **absolute** path |
| T3 default files (containers-auth.json(5) order) | 1. `$XDG_RUNTIME_DIR/containers/auth.json` 2. `$XDG_CONFIG_HOME/containers/auth.json`, or `$HOME/.config/containers/auth.json` when `XDG_CONFIG_HOME` is unset, empty or relative 3. `$HOME/.docker/config.json`, only while `DOCKER_CONFIG` is **unset** | `XDG_RUNTIME_DIR`/`XDG_CONFIG_HOME` absolute; `HOME` non-empty |

- A relative or empty location value is ignored. A set `DOCKER_CONFIG` hides `~/.docker/config.json`,
  even a relative one (as with Docker). `DOCKER_AUTH_CONFIG` is not read.
- Within one file, the first step that yields wins: `credHelpers[host]` > repository-path `auths` keys
  (longest path-segment prefix first; an unusable entry is skipped with a debug line) > `credsStore` >
  host `auths` keys (the existing exact spellings first, then other keys that normalise to the host,
  by raw key; the first present entry decides, no fall-through). Keys are normalised once
  (`normalise_key`: scheme → host key, `<docker alias>/v1` → `docker.io`, `h/ns/repo` → repo-path
  key); `credHelpers` keeps host keys only.
- Across files there is **no merge**: the first file (or T1 source) that yields for `(host, repository)`
  wins. Missing, unreadable or invalid-JSON files are skipped.
- Deviations, documented in the README: a `credsStore` miss falls through to host `auths` (Docker
  would stop); `$REGISTRY_AUTH_FILE` does not hide the other files (containers would).
- `identitytoken` (D70): a non-empty one beats `auth` and username+password in the same entry, and a
  helper answer with `Username = "<token>"` is one too. It is an OAuth2 refresh token:
  `POST {realm}` with `grant_type=refresh_token`, no GET fallback (`az acr login` writes both fields).
- Token cache key (D69) = `(host, realm, service, scope, cred_id)` (§6.7): a token is reused only with
  the credentials that obtained it, and tokens never leave their host.

*Credential helpers (D68, D72).* `docker-credential-<name> get` with `name` ∈ `[A-Za-z0-9_.-]+`,
named only by the trusted files above:
- Found in **absolute** `PATH` directories only, so a repository's `./docker-credential-x` never runs.
- Isolation: `env_clear()` plus an allow-listed environment taken from the run's env map, never the
  inherited process environment: fixed names (`HOME`, `USER`, `LANG`, `TZ`, `TMPDIR`, display and
  D-Bus, GnuPG and `SSH_AUTH_SOCK`, the proxy and CA-bundle variables, `DOCKER_CONFIG`) and prefixes
  (`XDG_`, `LC_`, `AWS_`, `CLOUDSDK_`, `GOOGLE_`, `AZURE_`, `PASSWORD_STORE_`); `PATH` rebuilt from its
  absolute entries only; pin-toolkit's own credential variables (`GITLAB_TOKEN`, `CI_JOB_TOKEN`,
  `GITHUB_TOKEN`, `DOCKERHUB_*`, `[hosts]` token variables) are never passed. cwd = `HOME`, else `/`,
  so a repository-planted `./gpg` or `./gcloud` is never found. pin-core still reads no process
  environment (`ResolverEnv.helper_env`, `run::HelperEnv`).
- Protocol: the server (validated host syntax) on stdin, no shell, no argv interpolation; stderr
  discarded; stdout capped at 64 KiB and never logged; 30 s timeout measured without joining the
  reader thread; fixed failure reasons; failure = no credentials from that step. Lazy per challenged
  host, memoised per run (§6.7).
- A helper that times out or overflows is killed and reaped; its own children are not (no process-group
  kill without libc and `unsafe`, D72). The run stays bounded because the reader is never joined.
- Credentials a helper returns for host H are used only for requests to H.

*Redirects and origins (D71): credentials stay on their origin.* One shared client builder:
- No request with a body and no token-endpoint request follows a cross-origin 307/308.
- Bodiless registry requests (manifests, tags, Hub API) follow same-origin redirects and cross-origin
  301–303/307/308, with `Authorization` stripped (reqwest strips it on a host/port change).
- The token endpoint follows same-origin redirects and cross-origin 301–303 only (POST → GET drops the
  body).
- The GitLab client follows same-origin redirects only, plus the same-host http → https upgrade
  (`PRIVATE-TOKEN`/`JOB-TOKEN` are custom headers that reqwest would forward).
- None follows https → http or more than 10 redirects; none sends `Referer`.
- A 401 from another origin than the request is refused; tag-list paging never leaves the base origin;
  an https registry never uses an http token realm.
- A refused redirect reads `redirect to {origin} refused ({why})`.

*Debug output (D66), an allow-list by construction.* `--debug`/`PIN_TOOLKIT_DEBUG` lines go to stderr
with the prefix `pin-toolkit: debug: `: `http {METHOD} {url} -> {code}` (+ `www-authenticate: {www}`),
`retry …`, `cooldown …`, `creds {host}/{repo}: {source}` or `none (searched: …)`,
`helper docker-credential-{name} for {server}: {reason}`, `creds gitlab {host}: …`.
- `{url}` = `redact_url` over `reqwest::Url`: userinfo and fragment dropped, every query value outside
  `{service, scope, page_size, page, per_page, n, last, search, order_by, sort}` printed as `REDACTED` (also in a
  `www-authenticate` realm).
- `{www}`: control and invisible-format (bidi) characters → `?`, cut to 512 bytes on a char boundary.
- Never printed: request headers (`Authorization`, `PRIVATE-TOKEN`, `JOB-TOKEN`), request or response
  bodies, credential values, helper stdout/stderr, serde or io error texts; reqwest errors are printed
  `without_url()`.
- `Trace::emit` replaces every control or invisible-format character of a line with `?` (code review
  M5 L1), so a server-chosen or repository-chosen value cannot drive the terminal.
- Leak tests: pin-toolkit `tests/debug.rs` plants `SECRET-VALUE` in every credential source and in a
  token realm query, on the success, 401 and invalid-JSON paths.

*Terminal output (code review M5 P1).* The human report on stdout and every stderr text that echoes
repository values (file paths, references, reasons, follow-ups, per-file errors, warnings, notices,
fatal errors) escape control characters (C0/C1, incl. ESC, BEL, CR, newline) and invisible-format
characters (bidi overrides) visibly as `\u{1b}` (`pin_core::term::escape`). JSON output is unchanged
(serde already escapes controls). Tests: pin-core `term::tests`, `report::tests::human_render_escapes_controls`;
pin-toolkit `tests/terminal.rs`.

**As built (M-C: trusted registries, the derived own registry path, remote reads; D190–D197, D202, D209, D211–D213; P §9.9, §9.11, §11):**
- *Whose.* A reference is **ours** when it is on a `trusted-registries` prefix (global/env/CLI only: a repo file exits 2), on the project's derived own registry path, on that path's whole registry host with `trust-gitlab-registry`, or — for a component or include — in a project on the project's own GitLab server (origin host, not a shared SaaS host, and the primary or bound by `token-env`/`registry` in the global `[hosts]`; D193). It is **own** when ours or matched by a `pin.own` entry (`Trust.own_extra`, which also matches GitLab projects, D191 amended); `pin.own` never makes a trusted destination. Registry entries are `host[:port][/path]` (host case-insensitive, `:443` dropped, Docker Hub aliases = `docker.io`, whole lowercase path segments); an entry naming a whole public registry (`PUBLIC_REGISTRIES`, `pin_core::registry_host`, D184) exits 2 — the list is a typo guard, not a boundary. `Trust` is pure (`ours(l, derived)`); the derived path is memoised per project in `Ctx` and computed only when a `whose` rule can apply (`needs_whose`) and no configured entry already decides (D190, D194).
- *Derived path (D195).* From the project's `origin` (`pin_core::git::origin`, read only when `.git`, its gitdir and common dir are owned by you or root and the files read are regular and ≤ 1 MiB; else no origin, with the refusal as the reason): 1. origin on gitlab.com → `registry.gitlab.com/{path}`; 2. GitLab CI (`GITLAB_CI`, matching `CI_PROJECT_PATH`/`CI_SERVER_HOST`) → `CI_REGISTRY_IMAGE`; 2b. global `[hosts."{origin}"] registry` → `{registry}/{path}`; 3. `own-path-api` and an allowed host → the projects API; 4. none. A path on a public registry is refused (step 1's registry.gitlab.com excepted). Unknown paths are reported on stderr once per project (D197): a warning when something is wrong, a `-v` note for configured states; a known path with `-v`. `trust-gitlab-registry` without a derived path warns once (D209, offline); on gitlab.com a `-v` note.
- *Remote reads (D196, D203, D206, D213).* `own-path-api` (default off) asks `GET /projects/{path}` (`container_registry_image_prefix`) of the origin host: only when the host is the primary (not gitlab.com or another shared SaaS host unless `remote-reads = true`) or bound globally by `token-env`/`registry`, allowed by `remote-reads`/`remote-read-paths`, and the project path is valid (`ProjectPath`: ≥ 2 segments of `[A-Za-z0-9_.-]`, not `.`/`..`, no `%`, D203 amended; `PathPrefix` per P §9.11, whole segments, no globs, no percent-decoding). The request is made by a one-off `GitLabClient::remote_read` with `Redirects::Never` (a `3xx` is `project moved`, no second request), with the credential the host already has; error echoes never contain the value. Without the gitlab-ci plugin the switch is `own-path-api: not built without the gitlab-ci plugin` (D213). Recommended: `remote-read-paths` for gitlab.com and other multi-tenant primaries.
- *Open (recorded in §14.1):* the global config at the default path still applies in CI for the trust keys until M-G builds PD44; the origin of a directory you own is believed.

## 8. Packaging and distribution

> Note (M7): "M6 design §…" in the as-built bullets and D-rows refers to `.superpowers/sdd/2026-11-11-m6/design.md`, an untracked local file (not in git). The committed text above is the authority.

### 8.1 Flake (crane)

- Outputs: `packages.<sys>.{default, pin-toolkit}`. On Linux also `pin-toolkit-static` (musl, `+crt-static`), `container` and `dist` (release tarball + `.sha256`). Plus `checks` (clippy `-D warnings`, nextest, fmt, cargo-deny, one build per single-plugin feature set, and pin-core with no and with each single resolver feature), `overlays.default`, `homeManagerModules.default` with the alias `homeModules.default`, and `devShells.default`.
- Systems: `x86_64-linux`, `aarch64-linux`, `aarch64-darwin`.
- Use crane, not `buildRustPackage`: `buildDepsOnly` caches dependencies across build, clippy and test, and crane documents a static-musl example. Sources: https://github.com/ipetkov/crane (v0.24.0) and its `examples/cross-musl`.
- `nix/package.nix` goes through `callPackage` with the argument `plugins ? allPlugins`. `allPlugins` is read from `crates/pin-toolkit/Cargo.toml` `[features]` via `importTOML`, so Cargo is the single source of truth. That gives `--no-default-features --features ${plugins}`, `postInstall` symlinks `pin-<p>` (plus `pin-ci` when `gitlab-ci` is included and the alias is kept, §6.6), `passthru.plugins`, and `meta.mainProgram = "pin-toolkit"`.
- Selecting plugins: `pin-toolkit.packages.${system}.default.override { plugins = [ ... ]; }`. The default set is `["gitlab-ci"]` (the only plugin today), so that list is the cached path; any other set (e.g. `[ ]`) is a different store path, so Cachix misses and it builds locally. (As built, M6 review.)
- Tests in the sandbox: no network, and live/oracle tests stay env-gated. wiremock binds to loopback, so darwin needs `__darwinAllowLocalNetworking = true`.
- Consumers must not set `inputs.pin-toolkit.inputs.nixpkgs.follows`, because that changes the store path and loses the Cachix hit. Document this.
- As built (M6): the toolchain is the flake's locked `nixpkgs-unstable` (rustc 1.99.1 at lock time, verified by the M7 spot check; D49). `pin-toolkit-static` is crane on `pkgsStatic` (static-pie, musl; `checks.static` runs `file -L`). The binaries keep their `.symtab` (stdenv strips with `-S` only): a full strip saves 22% (9.16 → 7.14 MB) but drops the symbol names in backtraces, an owner decision not taken. `checks` = the cargo gate legs as separate derivations sharing one `buildDepsOnly` (D51), `deny` (D52), the per-plugin layout checks, `hm-module` (D50), `workflows` (D56) and, on Linux, `static`, `container`, `dist` (D55). The nextest legs run with `debug-assertions` and `overflow-checks` on for the workspace crates (the release profile would otherwise turn them off). `publish = false` in the three crates (D52). `scripts/nix-check.sh` is the local entry point (untracked-file guard, `nix flake check -L`, `nix flake check --no-build --all-systems`).

### 8.2 Home Manager module

O1 (owner, 2026-11-09): **enabling is a build decision, configuring is a runtime decision.**
`plugins.<name>.enable` in Home Manager decides whether the plugin is *in the build*; everything
else about a plugin (whether it runs in a given repo, kinds, files, options) is configuration.

```nix
programs.pin-toolkit = {
  enable = true;
  package = <flake default>;                    # all plugins; the Cachix-cached store path
  plugins.<name>.enable = true;                 # generated from allPlugins; default true; = in the build
  settings = { };                               # → rest of config.toml (pkgs.formats.toml), no secrets
  # read-only: finalPackage
};
```

- `finalPackage` = `cfg.package` **unchanged** when every plugin is enabled (same store path as the
  flake default → Cachix hit; the owner's own setup). Otherwise
  `cfg.package.override { plugins = <enabled>; }` — a feature-trimmed build that is **not** in
  Cachix and compiles locally; the option description says so.
- The module writes `xdg.configFile."pin-toolkit/config.toml"` and adds `home.packages = [ cfg.finalPackage ]`.
- Assertion: an enabled plugin missing from `cfg.package.passthru.plugins` (custom package) fails evaluation.
- Runtime: `[plugins.<p>] run = false` (any config layer, incl. a repo's `.pin-toolkit.toml`) turns a
  built plugin off for that scope. A config that asks to run a plugin that is not in the build is
  reported once as `skipped (plugin <p> not in this build)` (exit unaffected); `pin-toolkit <p>`
  for a missing plugin exits 2 with the same message. CI uses the container image, which always
  has all plugins, so a repo's config behaves the same in CI regardless of a user's local build.
- As built (M5d, T-D11): the notice is the stderr line `pin-toolkit: skipped (plugin <p> not in this
  build)`, printed once per plugin and only in all-plugins mode, for a repo `[plugins.<p>]` table with
  `run ≠ false`. An explicit request (`pin-toolkit <p>`, `pin-<p>`, `--only <p>`, `PIN_TOOLKIT_ONLY` in
  all-plugins mode) exits 2 with `pin-toolkit: plugin <p> not in this build`.
- As built (M5e'): the file the module writes **is** the global config file (§7.1): `version = 1`,
  scalar `json`/`concurrency` and `[hosts]` (environment-variable **names** only — never secret
  values, the Nix store is world-readable). `settings` must stay within that schema; `[plugins.*]`,
  `update` and `release_age` are repository-level and do not belong in it.
- As built (M6, D50, D58): `plugins.<name>.settings` is dropped (a `[plugins.*]` table in the global file is a
  `deny_unknown_fields` error). `settings` is a submodule: `freeformType = toml.type` for `json`, `concurrency` and
  the rest (validated by the binary), and a strict `hosts` (`kind` ∈ `gitlab`, `helm-repo`, `oci`; `token-env`,
  `username-env`, `password-env` must be environment-variable names `[A-Za-z_][A-Za-z0-9_]*`; `ca-file` is a path, which
  the binary requires to be absolute (F3)).
  A value that is not a valid environment-variable name fails evaluation (a well-formed `ghp_…` name is accepted: the rule is names only). Module type errors can echo the offending value to the
  user's terminal (never to the store). The repo-only assertion (`version`, `plugins`, `update`, `release_age`)
  and the enabled-⊆-`passthru.plugins` assertion are kept; a custom package without `.override` fails clearly
  when a plugin is disabled.
- As built (M6, D49, D50): the generated file is validated at build time by `pin-toolkit config show` (run with
  `XDG_CONFIG_HOME` pointing at a directory that holds the generated file), but only when `buildPlatform.canExecute hostPlatform`; a
  cross-built generation copies the file unvalidated. `homeManagerModules.default` carries `_file` and a `key`, so
  the alias `homeModules.default` deduplicates. `finalPackage` is the same store path as the flake default when
  every plugin is enabled.

Source for `homeModules`: https://github.com/nix-community/home-manager/blob/master/flake-module.nix.

### 8.3 GitHub Actions, Cachix, releases

One workflow `ci.yml` (on PRs, pushes to `main`, `v*` tags). Every `uses:` is pinned by SHA with a
`# vX` comment, which is dogfooding.

> **Superseded (as built, M6):** the table below is the design sketch. As built: the `nix` matrix runs on `ubuntu-24.04`, `ubuntu-24.04-arm` and `macos-15`; the Cachix step is gated by `vars.CACHIX_CACHE` (D57); `manifest` needs `[images, binaries]`; `binaries` attests with `actions/attest` (D53); the `tag-version` job also checks ancestry of `origin/main` (D59). See §8.4 "As built" bullets and D49–D59.

| Job | Runs on | Does |
|---|---|---|
| `nix` (matrix `ubuntu-latest`, `ubuntu-24.04-arm`, `macos-latest`) | always | `cachix/install-nix-action` (v31), `cachix/cachix-action` (v17, cache `grburst-pin-toolkit`; pushes only on main and tags, so PRs and forks pull only), `nix flake check -L`, `nix build .#pin-toolkit` |
| `create-release` | tag, needs `nix` | checks that the tag equals `workspace.package.version`, then `gh release create $TAG --draft --verify-tag --generate-notes` **once** |
| `binaries` (matrix x86_64/aarch64, each built natively) | needs `create-release` | `nix build .#pin-toolkit-static`, tar.gz + `.sha256`, `actions/attest-build-provenance`, `gh release upload --clobber` |
| `images` (matrix per arch) | needs `create-release` | `nix build .#container`, push `ghcr.io/<owner>/pin-toolkit:<ver>-<arch>` with skopeo |
| `manifest` | needs `images` | `docker buildx imagetools create` for `:<ver>` and `:latest`, then attest |
| `publish` | needs `binaries`, `manifest` | `gh release edit $TAG --draft=false` |

This avoids the race of the naive design, where every matrix job runs
`gh release create … || true`: the release is now created exactly once, as a draft, and published
only after all assets exist. Use install-nix-action rather than DeterminateSystems/nix-installer-action,
because the latter now installs Determinate Nix by default and calls upstream Nix unsupported.
macOS ships through Cachix and `cargo install --locked` only: Nix-built darwin binaries reference
`/nix/store` dylibs. cargo-dist only becomes worth it if non-Nix installers become a goal.

- As built (M6, D54–D57, D59): the `nix` job's Cachix step runs only when the repository variable `CACHIX_CACHE`
  is set (`name: ${{ vars.CACHIX_CACHE }}`); the auth token `CACHIX_AUTH_TOKEN` is passed only on `push` events and
  `skipPush` is set on every other event. There is **no public probe** (D57). Runner labels are pinned
  (`ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`). An `advisories` job runs `cargo deny check advisories` (not a
  release gate, D52). Jobs: `tag-version` (tag `v*` only: the tag must equal `workspace.package.version` and the tag
  commit must be an ancestor of `origin/main`), `create-release` (needs `nix` and `tag-version`; fails when the
  release is already published and when `gh release view` fails with anything other than "release not found";
  otherwise keeps a draft or creates one with `--draft --verify-tag --generate-notes`, `--prerelease` when the tag
  contains `-`), `binaries` (matrix; `nix build -L .#dist`; `actions/attest` on `dist/*.tar.gz`; `gh release upload
  --clobber`), `images` (matrix amd64/arm64; skopeo pushes `<ver>-<arch>`), `manifest` (needs `images` and
  `binaries`; `:<ver>` and, unless `<ver>` contains `-`, `:latest`; `actions/attest` of the index digest) and
  `publish` (`gh release edit --draft=false`). Every release job has a `timeout-minutes`. `binaries` and `images`
  use no Cachix (D54). `artifact-metadata` is not granted (D53). The `workflows` check covers `*.yml` and `*.yaml`
  and runs `zizmor --offline`.

### 8.4 Container for GitLab CI

`dockerTools.buildLayeredImage`: the static binary, static busybox (GitLab needs `sh` and `grep`)
and `dockerTools.caCertificates`, plus `SSL_CERT_FILE`. There is **no Entrypoint**, so GitLab can
pipe the script into `sh` (https://docs.gitlab.com/ci/docker/using_docker_images/). Expect about
10–15 MB (design estimate; the as-built check is < 10 MB, §8.4). It is published to GHCR only.

```yaml
pin-check:
  image: ghcr.io/<owner>/pin-toolkit:<ver>@sha256:<digest>   # kept fresh by pin-toolkit itself
  script: [ pin-toolkit --check --json > pin-report.json ]
  artifacts: { when: always, paths: [pin-report.json] }
  rules: [ { if: $CI_PIPELINE_SOURCE == "merge_request_event" } ]
```
Registry credentials come from `$HOME/.docker/config.json` (as built, M6 review: pin-toolkit reads no `DOCKER_CONFIG` or `DOCKER_AUTH_CONFIG`), and GitLab credentials via `CI_JOB_TOKEN`/`GITLAB_TOKEN`. Private CAs needed F3
(design: reqwest with both `rustls-tls-webpki-roots` **and** `rustls-tls-native-roots`; until F3 the
`rustls-tls` feature used bundled roots only and ignored `SSL_CERT_FILE`). As built differently, see the F3
bullet below and D74.

- As built (M6, D53): `nix/container.nix` = `buildLayeredImage` of the static binary, a static busybox
  (`sh`, `grep`), `dockerTools.caCertificates`, `/tmp` mode 1777, `Env` `PATH=/bin` and
  `SSL_CERT_FILE=/etc/ssl/certs/ca-bundle.crt`, OCI labels and **no `Entrypoint` and no `Cmd`**. The check
  `checks.container` enforces these, the architecture per system (amd64/arm64), that `/bin/sh`, `/bin/grep`,
  `/bin/pin-toolkit` and the CA bundle resolve in the image, that `sh -c` runs, and an image size below 10 MB.
  Published to GHCR only: `ghcr.io/grburst/pin-toolkit` (per-arch tags `<ver>-<arch>`, then the index tags; D59).
  The image is pulled by digest (see the README's CI image section); only the index digest is attested (N3, optional follow-up).
- As built (F3, branch `f3`, commits F3.T1–T5 and the review fixes, D74): reqwest uses `rustls-tls-manual-roots` with one
  `rustls::ClientConfig` per run (pin-core `net::tls::Tls`, built lazily by `Ctx::tls()` for the registry and the
  GitLab client, never for `config show`). Trust = the bundled `webpki-roots` (always) + the system roots: the
  certificates of `SSL_CERT_FILE` / `SSL_CERT_DIR` (`:`-list) **of the env map** (`ResolverEnv.tls: TlsEnv`, filled by
  `TlsEnv::from_vars`; empty = unset) via `rustls_native_certs::load_certs_from_paths`, which replace the platform
  store when either is set, else `rustls_native_certs::load_native_certs()` (the platform store). A missing or
  unreadable variable target is not fatal (`tls roots: …` debug lines). A `[hosts."<h>"]` `ca-file` (`kind =
  "oci"`: required; `kind = "gitlab"`: optional next to the unchanged, required `token-env`, F3 review M; an
  absolute path, else a load error; PEM `CERTIFICATE` blocks) is read by pin-toolkit at the start of every
  run (after `config show` returned) into `TlsEnv.host_cas`; an unreadable/invalid file is fatal, exit 2,
  `hosts."<h>".ca-file: {path}: {reason}` (I/O error, `invalid PEM`, `no PEM certificate`, `invalid
  certificate`; never content). A custom `ServerCertVerifier` picks the root store per TLS server name: the
  host's name (key without port, ASCII-lowercased) gets the default roots + its CA files, every other name the
  default roots, so a redirect or token realm on another host never inherits the CA. A TLS failure ends the
  network error with a fixed reason (`: TLS: unknown certificate issuer`, … `handshake failed`). A transport error
  after a followed redirect ends its `http … -> error:` debug line with ` (at {hop})`, the failing hop's URL in the
  `redact_url` form (review L2: reqwest's error keeps the request URL; the redirect policy records the hop in a
  tokio task-local scoped to the attempt). The static
  container needs no change: its `SSL_CERT_FILE` is now honoured. Tests: pin-core `net::tls` unit tests and
  `tests/tls.rs` (rcgen test CA, a TLS endpoint in front of wiremock, a cross-host redirect and a token realm on
  another host, each failing without and passing with that host's CA), pin-toolkit `tests/tls.rs` (oci and gitlab
  `ca-file` through the binary; the bare run fails for the TLS reason).
- As built (DF1 part 1, branch `df1-gitlab-smoke`): root `.gitlab-ci.yml` (a `spec:` header with the `release-tag` input, then the jobs document; workflow rules: push pipelines of the default branch and of `v*` tags only). `dogfood` and `smoke` run on default-branch pushes with `ghcr.io/grburst/pin-toolkit:0.1.0@sha256:…`, the digest written by pin-toolkit itself; `dogfood` runs `--check --json` repo-wide (scope by `.pin-toolkit.toml`, D60), `smoke` runs `ci/smoke/smoke.sh`. `release-image` runs on `v*` tags, delayed 45 minutes, and is the one job image not digest-pinned (its image does not exist when the tag pipeline starts; pin-toolkit reports it `skipped (unparseable reference)`; D61). `ci/smoke/pins.yml` is the unpinned fixture (ECR Public alpine, the foreign component `gitlab.com/components/secret-detection@2.4.0`, own-project includes at `main` and `v0.1.0`); `smoke.sh` pins a copy, asserts five pins (since G1 both component forms: the root `component:` line and the include item `- component:` with `inputs:`) and a clean second `--check` with five ok (POSIX sh, busybox). `checks.gitlab-ci` is the offline half (YAML structure, shellcheck). What the smoke proves: the released image runs as a GitLab job image; the pins are written end to end over the job token (sent to gitlab.com, accepted on the tags and branches endpoints). What it does not prove: that the token is *needed* (all targets are public, so anonymous resolution would pass too); the new code on `main` (`dogfood` runs the last release); merge-request pipelines (none, by design); private-project access; arm64; image provenance (`gh attestation verify` stays the owner's check).

## 9. Migration of this repo

M4b-1 is merged (0e2047b), including `impl Default for PinOptions`. There is no compatibility layer
(D33): the safety net is snapshot review plus the byte-exact and idempotence properties (§11), not
frozen output. Rows are in execution order.

| Step | What | Safety net |
|---|---|---|
| S2 | YAML discovery spike: **done** 2026-11-10, adopt with caveats (§6.9) | — |
| M5a | Snapshot tests: a lib-level test runs every e2e fixture and snapshots `render_human()`, `to_json()` and the edited file contents (the builder may pick `insta`); mock-port URLs in reasons are redacted. Add the byte-exact and idempotence property tests over all fixtures. Add fixtures for R1, R2 (CRLF) and anchors/aliases; their first snapshots record today's wrong output. Plain tag `pre-pin-toolkit` (a reference point, not a compatibility baseline) | baseline |
| M5b | `git mv src tests` → `crates/pin-gitlab-ci/`. The package is still named `pin-ci`. Root workspace manifest, root `Cargo.lock`. Oracle path: `oracle.rs:21` `REPO = env!("CARGO_MANIFEST_DIR")` → `concat!(env!("CARGO_MANIFEST_DIR"), "/../..")` | all tests green, snapshots unchanged |
| M5c | Split out `pin-core`. First `git mv` image_ref, registry, gitlab, versioning and report verbatim, in move-only commits. Then add `Status`, `Splice`/`Finding`, the lazy feature-gated `Ctx` (§6.2, D36), `decide_image`/`pin_inline_image`, `Plugin` + `run::pin_file`. lib.rs becomes `GitlabCi`; today's `pin_files(paths, &PinOptions, &reg, &gitlab)` may survive as a test helper until M5d, not as API. Rename the package to `pin-gitlab-ci`. `is_sha` dedups into the ungated `git::is_commit_sha` (github shares it in M9). `discover.rs` moves verbatim. Fix R1 (`coalesce_comments`) and R2 (one shared `LineIndex`), one commit each. `main.rs` stays as the crate's `[[bin]] pin-ci` until M5d. Tests: mock_registry, registry_hosts, hub_api, gitlab_client and live_gitlab move to `pin-core`; e2e, e2e_components, live, oracle and fixtures stay in `pin-gitlab-ci`. Relative `.tmp` paths resolve per package and are still covered by the root `.gitignore` | snapshots unchanged except the reviewed R1/R2 diffs; properties green |
| M5c-y | **Done** (branch `m5cy-yaml-discovery`, 11 commits, last 7546e0f). Own step right after M5c (kept M5c manageable): `core::yaml` = saphyr-parser + fix-ups (§6.9); gitlab-ci discovery is path matching over `Vec<Node>`; the `discover.rs` line-scanner primitives are deleted (≈ −800 lines). Fixes R7, R8, R9. Also built: `PinTarget::Unsupported` (`skipped (block scalar)`, `skipped (multi-line scalar)`, §6.9), invalid YAML as a file error, the review carry-overs L1 and L7 (§14.1). Review fixes after 8515e54 (`.superpowers/sdd/2026-11-10-m5cy/fix-review.md`): tab after `key:` retry (H1), plain scalar next to a mask is `templated` (M1), comment guard `skipped (no safe place for comment)` (M2), bare CR is a `ScanError` (L1), `pin-ci` prints the earlier rows before a file error (L2) | discovery-parity test against a frozen record of the old output plus an exact exception table (§11); exactly 12 snapshots changed (`ci-anchors`, `ci-r2-crlf`, `ci-tags`, `ci-bom` × human/json/file), all reviewed |
| M5d | **Done** 2026-11-11 (branch `m5d-toolkit-binary`, 8f053e2 … 3941898 plus the docs close-out; plan `2026-11-10-pin-toolkit-m5d-toolkit-binary.md`, two review checkpoints, reviews in `.superpowers/sdd/2026-11-10-m5d/`; as built: §6.1–§6.8, §7.1–§7.3, §8.2). Minimal `pin-toolkit` binary, replaces `pin-ci`: walk, routing, `pin-toolkit gitlab-ci` and `pin-<plugin>` aliases (optional `pin-ci` alias, §6.6), `service` kind tag, combined report, exit codes 0/1/2, `--check`, memo. Config: repo `.pin-toolkit.toml` + env + CLI only (§7.1, D35). `CI_JOB_TOKEN` bound to `CI_SERVER_HOST` only (D37). Delete the crate's `[[bin]] pin-ci` | toolkit snapshots (human + JSON) over the M5a fixtures, diffs reviewed; exit-code table tests; repo `[hosts]` → exit 2; wiremock: `CI_JOB_TOKEN` never sent to another host |
| M5f | **Done** 2026-11-11 (branches `lm/m5f-docs-publish/M1`–`M3`, plan `docs/plans/m5f-docs-publish.md`): README restructured into toolkit overview + per-plugin sections (R5 drift verified gone in the M5d rewrite and re-checked against the binary; the `pin-ci` alias decision is stated in the Aliases section), `scripts/check-readme-anchors.sh`, LICENSE `MIT OR Apache-2.0` + manifest license keys (O4), superseded banner in the old spec. The GitHub full-history push (O3) is done: owner created `github.com/GRBurst/pin-toolkit` and pushed `main` (verified 2026-11-11, `main` == `abcd5c5`) | — |
| M5e' | **Done** (branches `m5e-m1-m3-m7`, `m5e-m2-fold`, `m5e-m4-wire`, `m5e-m5m6`; plan `docs/plans/m5e-global-config.md`; reviews `.superpowers/sdd/2026-11-11-m5e/`): global config layer (`$XDG_CONFIG_HOME` or `~/.config` → `pin-toolkit/config.toml`, written by the HM module), `[hosts]` bindings (D31), `config show [--origin]`, D45 message, `GITLAB_URI` (D48). Right before M6, whose HM module writes this file | precedence table tests; token-binding tests (§7.3) |

**Oracle, kept until DF1:** the root files stay unmodified and `tests/oracle.rs` is adapted to the new
crate API. `PIN_CI_LIVE` and `PIN_CI_ORACLE` keep their names; the command becomes
`cargo test -p pin-gitlab-ci --test oracle`. The owner decides its retirement after dogfooding.

**Latent bugs: fixed during the restructure (M5c), not preserved.** Each fix is its own commit that
deliberately updates its snapshot and gets a README note.

| ID | Issue (found by reading the code, not executed) | Handling |
|---|---|---|
| R1 | `apply_splices` sorts by `Reverse(start)` stably, so two insertions at the same offset come out in **reverse** input order. `include: [{project: a, ref: main}, {project: b, ref: dev}]` becomes `…]  # dev  # main`, with two comments and in reverse order | M5c: one combined comment per line, refs in source order: `  # main, dev` |
| R2 | `comment_insert_offset` computes line starts with `text.lines()` and `len()+1`. `lines()` strips `\r\n`, so offsets drift by one per earlier CRLF line, while `discover` uses `split_inclusive('\n')` | M5c: one shared `LineIndex`, comment inserted before `\r\n` |
| R3 | (not a bug) partial-write semantics and one semaphore per file shared by registry and GitLab calls | keep in `run` |
| R6 | new kinds (`helm-oci`, C3b) change output for existing CI files | intended; README note per kind; per-kind toggles (`kinds`) in config. C3b counts as the `component` kind |
| R7 | `discover()` keeps `&img` in an anchored value, treats the alias `*img` as a target, and treats `!reference [...]` and the tag in `!!str node:20` as (unparseable) targets (found by S2; the `ci-tags` fixture added in M5c-y) | M5c-y: **fixed** by parser discovery (§6.9): the definition is pinned once (`&img alpine:3.20@sha256:…`, `!!str node:20@sha256:…`); aliases, merge keys and `!reference` are not targets and have no row |
| R8 | `discover()` misses block children in two cases (found by the M5a fixture run): under CRLF a `key:\r` line counts as a key with a value, so `include:`/`services:` blocks and every job-nested `image:` are not targets; children of an anchored key (`.base: &base`) are never targets | not fixed in M5c (the hand-rolled code was deleted by M5c-y); recorded in the M5a snapshots (`ci-r2-crlf`, `ci-anchors`). M5c-y: **fixed** by parser discovery (CRLF block `include:`/`services:`/job `image:` and children of `.base: &base` are targets); those snapshots now pin them; listed with R7 and R9 as the documented parity exceptions |
| R9 | `discover()` misses every child of a first key behind a BOM (`\u{FEFF}default:`): `top_key` rejects the BOM-prefixed key (found while planning M5c-y; the `ci-bom` fixture) | M5c-y: **fixed** by parser discovery (a BOM is char 0 of the char→byte table); third documented parity exception; `ci-bom` gained the row for line 2 |
| R10 | four more legacy `discover()` bugs, found by the M5c-y review's differential over generated CI files; no fixture covers them: flow `image: { name: x }` / `{name: x}` makes the whole flow text an "unparseable" target; `services: [a:1, {name: b:1, alias: x}]` (flow services with an alias) is missed; a value followed by `\t# comment` includes the comment in the value; a multi-line flow include is not discovered (`flow_close` needs the closing brace on the same line) | M5c-y: **fixed** by parser discovery (§6.9); not parity exceptions (no fixture, no snapshot row) |

## 10. Milestones

S ≈ 1–2 tasks, M ≈ 3–4, L ≈ 5+. Each milestone gets its own plan in `docs/superpowers/plans/`.

| # | Milestone | Size | Behaviour change |
|---|---|---|---|
| M4b-1 | done (0e2047b): release-age guard, `Default` for `PinOptions`, oracle + README | M | planned feature |
| S2 | YAML discovery spike (done, §6.9) | S | none |
| M5a–c | snapshots → workspace move → core split + lazy resolvers + R1/R2 fixes (§9) | S + S + L | R1/R2 fixed (reviewed snapshot diffs) |
| M5c-y | done (7546e0f): gitlab-ci discovery on `core::yaml` (saphyr-parser + fix-ups) | M | R7, R8, R9 fixed (reviewed snapshot diffs); invalid YAML is a file error (exit 1 until M5d) |
| M5d | done (2026-11-11, … 3941898 + docs): minimal `pin-toolkit` binary (replaces `pin-ci`); repo config + env + CLI; `CI_JOB_TOKEN` → `CI_SERVER_HOST` only | M (built as 31 tasks + review fixes) | new binary; `pin-ci` kept as a plain argv[0] alias |
| M5f | done (2026-11-11): docs, license, GitHub full-history push (owner, verified) | S | none |
| M5e' | done (2026-11-16, branches `m5e-m1-m3-m7`, `m5e-m2-fold`, `m5e-m4-wire`, `m5e-m5m6`): global config (HM-written), `[hosts]` bindings, `config show --origin`, D45 message, `GITLAB_URI` (D48) | M | new config layer |
| M6 | **Done** (branch `m6-nix-release`, one branch for M1–M7; commits `M1.T1`…`M7.T2`, review fixes `M6-fix:` c7f91e1…c9d9c31; plan `docs/plans/m6-nix-release.md`; D49–D59): flake + crane + checks + HM module (M), GitHub Actions + Cachix (S), releases + container (M). Human prerequisites (O3): GitHub repo, Cachix cache + `CACHIX_AUTH_TOKEN`, GHCR push rights | L | none |
| DF1 | dogfood: the owner runs pin-toolkit on his real repos (locally via HM, in CI via the container). Each fix from real use is its own commit with reviewed snapshots | part 1 (GitLab smoke pipelines) implemented in `df1-gitlab-smoke` (D60, D61, §8.4 as built), unverified on gitlab.com until the first push (O9); owner-driven dogfooding continues (open) | yes, from real use |
| G1 | done: gitlab-ci C3b `include: - component:`, literal hosts (alias → V1, D73) | M | yes (new targets) |
| F3 | **done** (branch `f3`, F3.T1–T5 + review fixes; D74): native TLS roots + `SSL_CERT_FILE`/`SSL_CERT_DIR` + per-host `ca-file` (§8.4 as built); its `CI_JOB_TOKEN` half moved to M5d (D37) | S (built as M) | yes, documented |
| M4b-2 | done (branch `m4b2`, commits `M4b2.T1`…`M4b2.T17`; D75–D77): component/include `--update` (GitLab tag list, all pages, `order_by=version` requested but not relied on), comment-aware re-pin from the version comment (`existing_comment`/`version_comment`), verify in `--check` (D14), GitLab tag `created_at` for release age, version comment appended after an existing comment (G1 review M2) | M | yes |
| M4b-3 | done (branch `m4b3`, commits `M4b3.T1`…`M4b3.T26` and `M4b3.T13-fix`; D80–D85; plan `docs/plans/m4b3-moved-tag-guard.md`): moved-tag guard (exact/floating, block/warn/quiet, rules, `--accept-moved`, `-v`), GitLab Releases API dates and `release_age.undated`, Q3 text; T13 security-review fixes (registry digest header validated, release date max with the tag date, 403 text, class of prefixed versions) | M | yes |
| K | done (branch `k-config`, K.T1–K.T26; D100–D131; plan `docs/plans/k-config-consolidation.md`; security review `.superpowers/sdd/2026-11-14-config-review/security-review.md`): config consolidation — keys registry, kebab-case rename, strict parsing, `config check`/`config schema`, TOML `config show`, README Settings reference and Security, typed HM module (§7.1 as built) | L | yes: renamed keys and env variables (no hints, owner O2/O7), stricter values |
| M7 | done (branch `m7`, commits `M7.T1`…`M7.T28` and review fix-ups; D86–D98; plan `docs/plans/m7-helm-oci.md`): gitlab-ci `helm-oci` (C5): script-line shell tokenizer, OCI chart resolver (`+`→`_`, Accept, helm config mediaType check), `--update`, moved-tag guard, pushed-chart skip | M | new kind (default on, needs Helm ≥ 3.18) |
| M8a | done (branch `m8a`, commits `M8a.T1`…`M8a.T23` plus `M8a.T20-fix` and `M8a.T22-fix` (4140e6d..47b7c30); D132–D155; plan `docs/plans/m8a-helm-values.md`): helm plugin skeleton (`crates/pin-helm`, kind `values-image` only), H2 image strings (tag required), H3 image maps (digest key, `sha:` bare hex, O2 tag digest), `values.tag-digest` (§7.1), template masking limits (§6.9), per-finding splice validation (§14.1); README **Behaviour changes (M8a)** | M–L | new plugin, on by default |
| M8b | Chart.yaml/requirements deps (H1): `HelmRepoClient` (pin-core feature `helm-repo`; index.yaml, gzip, per-run cache, relative `urls`), OCI chart tags, `ver::semver` constraints, C5 `--version` ranges (D91), follow-ups | L | new kind |
| M8c | helmfile (H4), incl. `.gotmpl` via masking | M | new kind |
| M9 | github-actions plugin (A1–A3), `GitHubClient` (pin-core feature `github`) | M | new plugin |
| later | C6 classic `helm … repo/chart`, template scan for `tag-digest`, `--refresh-lock` (shells out to `helm dependency update`), `include:integrity`, `doctor` subcommand (§14.1 follow-ups) | — | — |

Order (D34): M4b-1 ✓ → S2 ✓ → M5a ✓ → M5b ✓ → M5c ✓ → M5c-y ✓ → M5d ✓ → M5f ✓ → M5e' ✓ → M6 ✓ → **DF1** → G1 ✓ → F3 ✓ →
M4b-2 ✓ → M4b-3 ✓ → K ✓ → M7 ✓ → M8a ✓ → M8b → M8c → M9 (K before M7's user-visible parts: owner, config review O3). Real use comes before Helm (owner, 2026-11-10): what dogfooding finds
shapes the core before the helm plugin builds on it. GitLab first (owner); distribution right after
the minimal binary, so dogfooding uses the real install path. M5f precedes M5e' because M6 needs the
GitHub repo, and M5e' precedes M6 because the HM module writes the global config.

## 11. Verification (per milestone gate)

| Property | Check |
|---|---|
| Byte-exact (hard invariant) | ∀ fixture f: the bytes outside `⋃ edits` are identical before and after (a property test over all fixtures and plugins): edits touch only the reference bytes |
| Idempotent (hard invariant) | ∀ f: a second run has 0 edits and every row is `ok`/`skipped` (wiremock) |
| Snapshot review | Snapshots of the human report, JSON report and edited files (M5a; toolkit output from M5d) fail on any output change. A change is accepted only by deliberately updating the snapshot, and the commit names it as intended. Oracle (`PIN_CI_ORACLE=1`) green while it is kept |
| Discovery parity (M5c-y) | ∀ fixture: parser discovery yields the old `discover.rs` targets except the documented R7, R8 and R9 cases (exact exception table; the old output is a frozen record, `tests/parity/legacy-discover.txt`, because the code is deleted), and ∀ spliceable target `text[span]` equals the value as written (plain, `'…'` or `"…"`) on its line. Fixtures cover non-ASCII before a target, BOM, CRLF, quoted value + `# comment`, `&anchor`/`!tag`, aliases, `<<:`, multi-document, a realistic pipeline; masked `{{ }}` is covered at unit level and by the helm values fixtures (consumer: M8a, D140–D141) |
| Lazy resolvers | a run whose files have no target of a kind constructs no client of that kind (construction counter in a test). pin-core builds with no resolver feature and with each one alone (flake checks) |
| Plugin isolation | `scan` is pure: unit tests with no network. Every single-plugin feature build compiles (flake checks) |
| Fail loud | Every auth, network, alias or resolver-construction failure yields `unresolved` and exit 1. A YAML parse error or a global-only key in the repo config yields exit 2 (from M5d) |
| Planted violations | Each new check is first seen red: flip a byte outside a span; revert the R1/R2 fix (its snapshot fails); use `Marker::index()` as a byte offset, or drop the quoted-span re-scan (parity fails); build a resolver eagerly (lazy test fails); put `[hosts]` in a repo file |

## 12. Decisions

| # | Decision | By | Reason |
|---|---|---|---|
| D1 | New project pin-toolkit (working name), open source on GitHub, its CI builds releases and pushes to Cachix | owner | — |
| D2 | Installable and customisable via a Home Manager module (plugins on/off) | owner | O1: HM enable = in the build (all enabled → cached default package); runtime `run`/kinds/settings = configuration |
| D3 | Rust for anything beyond thin glue | owner | — |
| D4 | Pin rule (§3) | owner | — |
| D5 | Approach A: shared core library and plugins by file format, each also standalone. Per-kind toggles. One pass, one report, one exit code | owner | — |
| D6 | gitlab-ci scope: images, services, components, includes, `helm … oci://` script lines. helm scope: Chart.yaml deps, values images, helmfile ("all helm files possible") | owner | — |
| D7 | GitLab-centric first, easy to extend (github-actions) | owner | — |
| D8 | Steer this repo into pin-toolkit | owner (stated as likely) | — |
| D9 | One multi-call binary plus cargo features per plugin (default all) | my call | shared cache and one artifact; features enable the "not installed" override cheaply |
| D10 | Plugin = pure `scan` + async `resolve` that owns policy. Core owns resolvers, cache, edits, run, report. No core `Reference` enum | my call | policy is format-specific; a pure scan keeps a WASM path open |
| D11 | One file = one plugin. Overlapping splices → unresolved | my call | no conflict resolution needed |
| D12 | Crates `pin-core`, `pin-gitlab-ci`, `pin-helm`, `pin-github-actions`, `pin-toolkit`. Aliases `pin-<plugin>`. **Changed:** no `pin-ci` legacy mode; `pin-ci` at most a plain alias of `pin-toolkit gitlab-ci` if cheap, else dropped; the README says which | my call; `pin-ci` part owner (2026-11-10) | short names; no users to stay compatible with |
| D13 | Exit codes 0/1/2 (§6.5). **Changed:** no legacy 0/1 | my call; owner (2026-11-10) | no compatibility layer |
| D14 | `--check` (dry-run + exit 1 on any change). Verify comment↔SHA from M4b-2. As built (M4b-2, D75): a pinned SHA with one version comment is re-resolved every run; a mismatch is a `pinned` row, so `--check` exits 1. M4b-3: a moved exact git tag blocks (D80): `unresolved`, exit 1 in every mode | my call | CI gate (pinact precedent) |
| D15 | JSON keeps pin-ci's shape and adds `schema_version`, `plugin`, `kind`, `plugins`, `follow_ups`. **Changed:** no byte-identity with pin-ci's JSON | my call; owner (2026-11-10) | continuity of design; stable from the first release |
| D16 | Disabled kind → no row | my call | explicit user choice, not a silent skip |
| D17 | TOML config, layering and merge rules as in §7.1. `version = 1`. Unknown keys are errors | my call | pinact/Renovate precedent |
| D18 | Host and credential bindings only in global config, env or CLI. Repo config may only reference | my call | prevents token exfiltration |
| D19 | Per-run memo cache, errors included, no disk cache | my call | consistency without staleness |
| D20 | Release age everywhere timestamps exist. Unknown age = allow (configurable). Default off | my call | matches today |
| D21 | Chart deps: pin = highest stable match of the constraint, constraint kept as comment. `--update` = highest within the recorded constraint; with no constraint, the image policy (same major, `--update-major` lifts it) | my call | respects author intent; consistent with images |
| D22 | Never write Chart.lock/helmfile.lock. Report follow-up commands | my call | aggregate digest is fragile to recompute (Go JSON details) |
| D23 | `helm-oci` default on in the toolkit (needs Helm ≥ 3.18, released 2025-05; Helm ≤ 3.17 ignores the digest of `oci://h/c:V@sha256:D` — plan review H1). helmfile OCI digest default off | my call | old helm is rare; helmfile support is too new to verify |
| D24 | Hand-rolled Masterminds constraint subset in `ver::semver` (unchanged). **Changed:** the "no YAML parser" clause is replaced by D32 | my call; YAML clause owner (2026-11-10) | Cargo `semver` semantics differ |
| D25 | **Changed:** R1/R2 fixed during the restructure (M5c), not preserved; F1/F2 are no longer milestones. R1 → one combined comment `  # main, dev` | owner (2026-11-10) | no users to stay compatible with; fixing while the code moves is cheaper |
| D26 | C3b (`include: - component:`) added in G1 (legacy clause dropped) | my call | GitLab's documented component form; today it is not a target. As built (G1): literal hosts only (D73) |
| D27 | crane, systems as in §8.1, `homeModules` alias, install-nix-action + cachix-action, SHA-pinned actions, release created once | my call | §8 |
| D28 | Container on GHCR only, no Entrypoint, busybox + CA certs | my call | GitLab image requirements |
| D29 | `PIN_CI_LIVE`/`PIN_CI_ORACLE` names kept. No crates.io publish. No `unpin`. **Changed:** oracle kept until DF1, adapted to the new crate API; the owner decides retirement after dogfooding | my call; owner (2026-11-10) | scope control |
| D30 | A version **range** (H1 Chart.yaml/requirements, H4 helmfile) on a line that already has a trailing comment → `skipped (existing comment; pinning would lose constraint <c>)`. The constraint is never dropped. `--update` reads a recorded constraint only from a comment that is entirely `# <constraint>` and parses as one; any other comment counts as "no recorded constraint" (→ the image policy of D21). Exact versions and C3/C4 keep today's rule: pin, no second comment | my call (builder check) | never lose author intent; never misread an unrelated comment |
| D31 | `GITLAB_TOKEN` only to the primary host (`--gitlab-host` > `CI_SERVER_HOST` > gitlab.com); other `gitlab-hosts` anonymous unless bound in global `[hosts]` (§7.3) | my call (builder check) | least privilege; repo config cannot widen it |
| D32 | YAML discovery via the span-preserving `saphyr-parser` (S2: adopt with caveats); char→byte table, quoted-span re-scan, property skip, `{{ }}` masking (§6.9). Edits stay byte splices. Aliases/merge keys/`!reference` are not targets. Parse error → file error (as built: `ScanError` → `FileError::Parse`; exit 1 until M5d, then exit 2), no `discover.rs` fallback | owner (2026-11-10); parse-error rule my call | robust structure handling (flow, anchors, multi-doc) without giving up byte-exact edits; fixes R7–R9 |
| D33 | No compatibility layer: no `pin-ci` legacy mode, legacy exit codes or JSON, legacy goldens, A/B script or compat tag. Snapshot tests replace goldens. Byte-exact, idempotent edits stay hard invariants with property tests | owner (2026-11-10) | never used in the real world; no users |
| D34 | Order: M5a–c → M5c-y → M5d → M5f → M5e' → M6 → DF1 → G1 → F3 → M4b-2 → M4b-3 → M7 → M8a–c → M9 (§10) | owner (2026-11-10); M5c-y, M5f/M5e' placement my call | real use before Helm; M6's HM module needs the global layer |
| D35 | Smaller config first: M5d reads repo `.pin-toolkit.toml` + env + CLI; the global layer, `[hosts]` and `config show --origin` come in M5e'. D18 holds from M5d: a repo file never binds credentials (global-only keys → exit 2) | owner (2026-11-10) | dogfood sooner; no window in which a repo can bind a token |
| D36 | Resolvers (`oci`, `gitlab`, `helm-repo`, `github`) are pin-core cargo features, each built lazily on first use; plugin crates enable what they need; no extra crates (§6.2) | owner (2026-11-10) | `Ctx` is no god object; trimmed builds compile only the clients they use |
| D37 | `CI_JOB_TOKEN` bound to `CI_SERVER_HOST` only, in M5d (pulled from F3, which keeps only native TLS roots) | my call | security fix: today it can reach gitlab.com; must hold before DF1 runs in CI |
| D38 | Plugins resolve only via `Ctx` entry points (`oci_digest`, `oci_tags`, `oci_tag_times`, `gitlab_resolve`; helm-repo/github alike), never via a raw client; the clients are crate-private (§6.2) | my call (2026-11-10, M5a–c plan review) | memo (§6.7) and token binding (D31, D37) in one place; no plugin can bypass them |
| D39 | Routing (M5d T-D10): an explicit file with a plugin subcommand or alias is claimed regardless of globs; in all-plugins mode an explicit path claimed by 0 or 2+ enabled plugins is exit 2 before the run; a **walked** file claimed by 2+ plugins is a per-file error under the first claimant, not routed, the other files run, exit 2 | main (2026-11-10, M5d plan Open 3; walked part PR-L11) | one file = one plugin (D11); one ambiguous glob must not stop every run (e.g. `.gitlab/ci/values.yaml` under gitlab-ci and helm in M8) |
| D40 | GitLab primary host = `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` > `GITLAB_URI` (D48) > `CI_SERVER_HOST` > gitlab.com; resolve set = {primary} ∪ `gitlab-hosts`; `CI_SERVER_HOST` is not added implicitly (M5d T-D12; `GITLAB_URI` added in M5e') | main (2026-11-10, Open 10) | D31 + D37; credentials follow only bound hosts |
| D41 | `ignore` keys: the value with quotes stripped for image/service/component, `{project}@{ref}` for includes; `*` (crosses `/`, may be empty) and `?` over the whole key; an ignored target has no row and no count (M5d T-D17) | main (2026-11-10, Open 4) | `registry/*` must match nested repos; ignoring is an explicit choice like a disabled kind (D16) |
| D42 | Human report: `plugin:kind` after `file:line`; the total summary line always, one line per plugin when more than one plugin ran, then `follow-up:` lines; per-file errors on stderr in both modes (M5d T-D21) | main (2026-11-10, Open 5, PR-L1) | §6.4 verbatim; errors on stdout would corrupt `--json` |
| D43 | Fatal errors (exit 2 before the run) print nothing on stdout, also with `--json` (M5d T-D22) | main (2026-11-10, Open 6) | a half-written report is worse than none; CI reads the exit code |
| D44 | CLI `--only`/`--skip` with a plugin subcommand or alias is exit 2; env `PIN_TOOLKIT_ONLY`/`PIN_TOOLKIT_SKIP` are ignored in subcommand/alias mode (M5d T-D28) | main (2026-11-10, Open 15, PR-L6) | ambiguous intent on the command line; a CI-wide env value must not break `pin-ci` |
| D45 | **Implemented in M5e'** in pin-core `Ctx::gitlab_resolve`: a failed lookup on a host with no credential (not the primary with `GITLAB_TOKEN`, not `CI_SERVER_HOST` with `CI_JOB_TOKEN`, no non-empty `[hosts]` binding) → `unresolved (<host>: not trusted for credentials — bind it in <path>)`, `<path>` = the global config path (computed from env, even with `--no-config`), else `~/.config/pin-toolkit/config.toml`. As built, the rewrite covers **every** client error — `401`/`403`/`404`, `429`, network and malformed responses alike (narrowing to auth-shaped errors is a post-DF1 follow-up, M3 review M1). In M5d an unbound host resolved anonymously with the plain `unresolved` reason (M5d T-D30) | main (2026-11-10, Open 17, PR-M6 option b) | the message names the global config, which exists only from M5e' |
| D46 | JSON `plugins` keyset = the enabled plugins (zero summary when a plugin found nothing); per-plugin `errors` sorted by `(file, line)` whatever their origin; the per-plugin human lines count only plugins that ran (routed files), not conflict- or walk-error-only entries (M5d review-2 L7) | main (2026-11-11) | a consumer can read `plugins["gitlab-ci"].summary` on an empty repo; deterministic output |
| D47 | An explicit directory outside the git root is matched relative to its own git root (else the directory itself); walk errors are per-file errors (exit 2); bad ignore-file lines only warn (M5d review-2 M1, L3) | main (2026-11-11) | `--check ../other` must not be a silent green; §6.3 treats read failures as per-file errors |
| D48 | `GITLAB_URI`: a GitLab URL (scheme optional, any case) reduced to `host[:port]` for the primary chain (D40); a value with credentials (`@`) is rejected; an invalid value exits 2 before any request, even when `--gitlab-host` is given (consistent with `CI_SERVER_HOST`); it never carries `CI_JOB_TOKEN` (D37); a URL under a relative root (`https://ex.com/gitlab`) makes `ex.com` the primary | owner (2026-11-11, M3 review N3) | one host spelling to audit; invalid host values are fatal everywhere (host-syntax rule); no second source for the job token |
| D49 | Toolchain = the flake's locked `nixpkgs-unstable` (rustc 1.99.1 at lock time, verified by the M7 spot check; the 9.16→7.14 MB strip figure is from the M6 builder's notes, not re-verified on the review machine); no rust-overlay and no `rust-toolchain` file; the static build = crane on `pkgsStatic` (static-pie, musl) | main (2026-11-16, M6 design §1 #1, §3) | one toolchain for `nix develop`, checks and releases; the lint drift the flake's 1.99 toolchain flagged (commit da0a36b) is fixed in the test helper; the owner's local rustc 1.95 is unaffected by the fix |
| D50 | HM `settings` is the global config only (`json`, `concurrency`, strict `hosts`); `plugins.<name>.settings` is dropped; repo-only keys (`version`, `plugins`, `update`, `release_age`) fail an assertion; the file is validated at build time by `pin-toolkit config show` when the build platform can run the host platform. `config show` must stay independent of the filesystem beyond the config file: a future stat of `ca-file` would break the sandboxed validation | main (2026-11-16, M6 design §6, §9) | the binary is the schema (no second parser in Nix); no secret or plugin table in the world-readable store |
| D51 | Gate legs as separate flake checks sharing one `buildDepsOnly` (fmt, doc, nextest, nextest-no-default, clippy, feature-matrix, d38, deny, layout), instead of running `scripts/gate.sh` inside Nix (§14.1 DF1/M6); tests via cargo-nextest with debug-assertions and overflow-checks on in the workspace crates; zero sandbox skips; `scripts/gate.sh` stays the developer's cargo gate. No doctest check: no doctests exist, and nextest does not run them (the design's proposed `cargoDocTest` is not added; add it with the first doctest) | main (2026-11-16, M6 design §4, §9) | one gate definition per leg; Cachix must not receive cargo artefacts from leaf checks |
| D52 | cargo-deny bans, licenses and sources run offline in the `deny` check (`deny.toml`); advisories are a separate `advisories` CI job that does not gate releases (needs the network), with the policy in an explicit `[advisories]` table (`unmaintained = "workspace"`, `yanked = "deny"`); the three crates are `publish = false` | main (2026-11-16, M6 design §4, §11 Q1) | an upstream advisory must not block shipping a fix; no crates.io publish (D29) |
| D53 | Release assets = `packages.dist` (Nix-built, checked by `checks.dist`); attestation via `actions/attest` v4.2.2 (not `attest-build-provenance`); `artifact-metadata` is not granted (a User-owned repository) | main (2026-11-16, M6 design §5.1, §5.3) | the attested bytes are a Nix output; the attest action is the one GitHub's wrapper points to |
| D54 | Cachix as built: the `nix` job's Cachix step runs only when the repository variable `CACHIX_CACHE` is set; `CACHIX_AUTH_TOKEN` is passed only on `push` events (main, `v*`), `skipPush` otherwise; the release jobs (`binaries`, `images`) build without Cachix | main (2026-11-16, M6 design §5.4 as amended by D57) | PRs and forks never receive the token; releases attest only source + cache.nixos.org bytes |
| D55 | Checks run on all 3 systems, except `static`, `container` and `dist`, which are Linux-only (`lib.optionalAttrs isLinux`); `packages.aarch64-darwin` attrNames = `[default, pin-toolkit]` | main (2026-11-16, M6 design §2, §4) | no static or image outputs on darwin; darwin and aarch64 are evaluated locally, built in CI |
| D56 | `checks.workflows`: actionlint + shellcheck, `zizmor --offline`, every `uses:` pinned by a 40-hex SHA with a `# vX` comment, top-level `permissions` an empty map and every job's `permissions` a map; covers `*.yml` and `*.yaml` | main (2026-11-16, M6 design §4, §5.1; review fixes B-M1, B-L1) | a missing or weaker permission block or an unpinned action fails the flake check, not a release |
| D57 | The Cachix gate is the owner-set repository variable `CACHIX_CACHE` (`if: vars.CACHIX_CACHE != ''`), not the design's public probe of `pin-toolkit.cachix.org/nix-cache-info` (M6 design §5.4 superseded). Cache names on cachix.org are first-come: a probe would let whoever registers `pin-toolkit` first make CI trust their signing key | M6 review (code-review-m4-m6 M4), fix cd3c021 | the owner controls the trust root; the token is still push-only (D54); optional later: an environment restricted to `main` and `v*` (N5, §14.1) |
| D58 | HM `settings.hosts` is strictly typed: `kind` is an enum (`gitlab`, `helm-repo`, `oci`), `*-env` values must be environment-variable names, unknown keys fail evaluation; a value that is not a valid environment-variable name fails at evaluation (names only: a well-formed `ghp_…` name passes). Other global keys stay free-form and are validated by the binary | M6 review (code-review-m4-m6 B-M3), fix c9d9c31 | a pasted token must not reach the world-readable store; the binary stays the schema for the rest |
| D59 | Release gates: `tag-version` requires the tag commit to be an ancestor of `origin/main`; `create-release` fails on a published release and on `gh` errors other than "release not found"; `manifest` needs `[images, binaries]` so `:<ver>` and `:latest` appear only after every asset exists; a tag with `-` is a pre-release and never moves `:latest` | M6 review (code-review-m4-m6 B-M2, B-M4, N4), fixes cd3c021 | a tag from a branch cannot release; a published release is never modified by CI; a failed binaries job leaves no public tag to rewrite |
| D60 | gitlab-ci scope of this repository: `.pin-toolkit.toml` sets `[plugins.gitlab-ci] files = [".gitlab-ci.yml", ".gitlab/ci/**/*.yml"]`, which replaces the defaults, so the repo-wide run checks only the real CI config; `ci/.gitlab-ci.yml` (the oracle's input) stays unpinned. No `ignore` entries (they are per reference, not per file) and no `.ignore` file (it would hide `ci/` from rg and fd) | orchestrator (DF1 design §1 fact 2, §2.1) | a repo-wide walk must neither pin the oracle sample nor hide it from developers' tools |
| D61 | Tag job without a digest: `release-image` takes the pipeline input `spec:inputs:release-tag` (default `$CI_COMMIT_TAG`) and `image: ghcr.io/grburst/pin-toolkit:$[[ inputs.release-tag \| expand_vars \| truncate(1,64) ]]` (drops the `v`, GHCR tags have none); `when: delayed` and `start_in: 45 minutes` sit in its rule (never at job level); no CI/CD variable. Fallback (B), not built: the release tarball and its `.sha256` fetched in the digest-pinned ECR alpine, `sha256sum -c`, same delay; the owner switches only if gitlab.com rejects (A). `ci.yml` stays untouched | orchestrator (DF1 design §10 #1–2, §3) | the image is the artefact under test and is not there when the tag pipeline starts; the 45-minute delay is about 3× the measured 16-minute release run. Unverified on gitlab.com until the first `v*` tag (owner) |
| D62 | Without PATHS the walk starts at the current directory; `--repo-root` (CLI only, no PATHS) starts at the git root. Repo config, `files` globs and `ignore` stay relative to the git root; display paths stay relative to the cwd. | owner (DF1 2026-11-12), main | Running in a subfolder means "this part"; cwd-relative paths stay clickable. |
| D63 | `[walk] gitignore = false` (global + repo), `PIN_TOOLKIT_GITIGNORE`, `--no-gitignore` turn off git's ignore sources (.gitignore, info/exclude, global excludes); `.ignore` files stay honoured. | owner, planner | Opt-out for generated-but-pinned files; `.ignore` remains the per-repo hatch. |
| D64 | Default concurrency 4. HTTP 429/503 are retried: ≤4 attempts, `Retry-After` (seconds/HTTP-date) honoured up to 30 s (longer, or a delta that overflows: give up at once), else 1 s·2ⁿ⁻¹ (cap 8 s) with half jitter, 60 s wait budget per request (cooldown waits included), a cooldown per `host:port` that keeps the later deadline; the final error text is unchanged; one debug line per retry, give-up and cooldown wait. Clock injected for tests. | owner, main, planner, plan review | public.ecr.aws rate-limited after 2 lookups; Hub's hourly limit must fail fast. |
| D65 | Image-valued keys outside `image:`/`services:` are pinned only via `[plugins.gitlab-ci] image-paths` / `--image-path` (dot keys, `*` = one key or index segment, every YAML document), as kind `image`, and only on scalars no built-in rule claims. Not built in. | owner rule, main | Inputs named *image* often hold non-images; pinning a component default changes every consumer; built-in kinds and include refs must not be stolen. |
| D66 | `--debug` / `PIN_TOOLKIT_DEBUG` print HTTP, retry, cooldown and credential-source lines to stderr (live), built from an allow-list (URLs redacted via `reqwest::Url`); never secrets, auth headers, bodies, helper output or serde/io texts; not a config-file key. | owner, main | Diagnose auth and rate limits without leaking. |
| D67 | Registry credential tiers: T1 per-host env > T2 `$REGISTRY_AUTH_FILE`, `$DOCKER_CONFIG/config.json` > T3 `$XDG_RUNTIME_DIR/containers/auth.json`, `$XDG_CONFIG_HOME` (else `~/.config`)`/containers/auth.json`, `~/.docker/config.json` (only while DOCKER_CONFIG is unset). Relative location values are ignored. Within a file: credHelpers[host] > repo-path auths (longest prefix) > credsStore > host auths (today's spellings first, then other host keys by raw key; the first present decides). Keys are normalised (scheme → host key, `<docker alias>/v1/` → docker.io), and so is the lookup host. First file that yields wins; no cross-file merge. Deviations: a store miss falls through (Docker would not); `$REGISTRY_AUTH_FILE` does not hide the other files (containers would). | owner, main, plan review | More specific wins; explicit beats implicit; containers-auth.json(5) order. |
| D68 | Credential helpers: `docker-credential-<[A-Za-z0-9_.-]+> get`, found in absolute PATH dirs only, run with `env_clear()` plus an allow-listed environment (absolute PATH only, never pin-toolkit's own credential variables) and HOME (else `/`) as cwd; server on stdin, stderr discarded, stdout ≤64 KiB never logged, 30 s timeout without joining the reader, fixed failure reasons; lazy per challenged host, memoised per run per (helper, server); failure = no credentials from that step. | owner, planner, main (H3, H4) | Docker-compatible; cannot run repo-planted binaries or tools; cannot leak via logs; a forking helper cannot stall the run. |
| D69 | Bearer token cache key = (host, realm, service, scope, credential identity). | owner, planner | Per-repo credentials must not share a token when a registry's scope is not per repo. |
| D70 | A non-empty `identitytoken` (config, beating `auth` and username+password in the same entry; or helper `<token>`) is an OAuth2 refresh token: `POST realm grant_type=refresh_token`; no GET fallback. | brief, planner, main (H1) | Docker/distribution semantics; `az acr login` writes both fields, and only the refresh token works. |
| D71 | Credentials stay on their origin: one shared client builder; no request with a body and no token-endpoint request follows a cross-origin 307/308; bodiless registry requests (manifests, tags, Hub API) follow same-origin redirects and cross-origin 301–303/307/308 (Authorization stripped), the token endpoint same-origin and cross-origin 301–303 only, the GitLab client same-origin only plus the same-host http → https upgrade; none follows https → http or more than 10 redirects, none sends Referer; a 401 from another origin than the request is refused; tag-list paging never leaves the base origin; an https registry never uses an http token realm; a refused redirect says `redirect to {origin} refused ({why})`. (Revised after the M3r security review, H1: registry.k8s.io 307s cross-origin.) | main (plan review H2), planner | reqwest strips only Authorization/Cookie cross-host; custom headers (PRIVATE-TOKEN) and 307/308 bodies (refresh token) would follow. |
| D72 | A helper that times out or overflows its output cap is killed and reaped; its own children are not (no process-group kill without libc and `unsafe`); the run is bounded regardless, because the reader thread is never joined. | main (plan review H4), planner | No new dependency or unsafe code; the timeout guarantee holds. |
| D73 | G1 pins C3b for literal hosts only. A component whose host is a CI variable (`$CI_SERVER_FQDN`, `$CI_SERVER_HOST`, `${…}`), in either form (C3, C3b), is `skipped (templated host)`: no client, no request, no host mapping. The `$CI_SERVER_FQDN`/`$CI_SERVER_HOST` alias moves to variable resolution V1 (its design §6.6/VD23 computes the host with different rules) | owner (2026-11-12, `.superpowers/sdd/2026-11-12-variables/open-questions.md` Q6); reason text planner's call | one rule set for the alias; no silent skips; no credential sent to an assumed host. Review M1 (2026-11-13): a `$` after a literal host (`…@$CI_COMMIT_SHA`, `@$[[ inputs.version ]]`) is `skipped (templated reference)` without a request, as `include: ref: $X` (before: a credentialed request that 404s, turning a green `--check` red) |
| D74 | TLS trust (F3): bundled `webpki-roots` always + system roots (`SSL_CERT_FILE`/`SSL_CERT_DIR` of the env map, else the platform store) + a per-host `ca-file`, in **one** client per kind with a per-server-name verifier instead of per-host clients. The `ca-file` sits on a `kind = "oci"` binding (required) or a `kind = "gitlab"` binding (optional, next to the required `token-env`; F3 review M: one key per host, so a self-hosted GitLab with a private CA and a token binding needs no alias key); it covers its host name on every port, case-insensitively, for every client of the run (registry, token endpoint, GitLab API), and no other name. Unusable `ca-file` = exit 2, naming the file, never content; relative `ca-file` = config error; missing `SSL_CERT_FILE` = debug line only. pin-core reads `SSL_CERT_*` from the env map; only `rustls_native_certs::load_native_certs()` (called when the env map has neither) consults the process env itself — in the binary the env map is the process env, so the result is the same (except an empty or non-UTF-8 value, §14.1; in tests it is not: the Nix sandbox sets `SSL_CERT_FILE=/no-cert-file.crt`, so tests that count `tls roots` lines set the env-map path). Not reqwest's `rustls-tls-native-roots`: it reads the process env below the binary edge and cannot scope a CA to a host. | main (F3 brief), impl-f3 | Private CAs (corporate machines, the static container's `SSL_CERT_FILE`) without weakening D62–D72: token cache, redirect, cooldown and credential rules stay per host; a redirect to another host is verified against that host's roots only. |
| D75 | M4b-2 comment model: pin appends `  # <ver>` at the line end, also after an existing comment (G1 review M2). A pinned SHA's version is its line's last comment segment when that is one item (no whitespace, `,`, `#`, quotes, brackets), the target's comment place is safe and no other target (component, include or image; review N4) shares the line; otherwise the SHA is `ok` without a request. Such a ref is re-resolved every run: a different SHA is a `pinned` row (re-pin, comment kept), so `--check` exits 1 (D14 verify). `--update` bumps pinned and unpinned components and includes; for a pinned ref the comment item is replaced | planner (M4b-2 plan), main | mirrors image re-pin; no new status; Renovate does not read these forms (§2) |
| D76 | GitLab tag list: `GET /projects/:id/repository/tags?order_by=version&sort=desc&per_page=100&page=n`, all pages via `x-next-page` (must increase; at most 1000, D78), page URLs from the base URL only (D71); memo `(host, project)` with errors; candidate = `ver::docker::pick_latest_stable` over the names (GitLab's order not relied on); the picked tag's SHA is the list's `commit.id`; errors `tag list: {e}` | planner (M4b-2 plan) | same versioning as images; no response URL is followed; one request fewer per update |
| D77 | Release age for GitLab tags: the tag's `created_at`; null (lightweight tag) or unparseable → unknown → `release_age.unknown` (`allow`: eligible; `block`: not; `skipped (release age unknown ({host}; release_age.unknown = block))` when the newest candidate is unknown and nothing older qualifies). Guard iff `min_age_days > 0`. `pick_dated` (pin-core `ver::age`) is the shared double-pick | planner (M4b-2 plan); owner may revise (commit date / Releases API) | spec §6.8; the commit date can make a fresh release look old |
| D78 | M4b-2 review fixes. Every commit id from a GitLab response (single tag/branch, job-token branch list, tag list) must be a 40-hex lowercase SHA (`git::is_commit_sha`), else `gitlab api: malformed response`: the row is `unresolved`, nothing is written (H1; an anonymous `gitlab-hosts` host is untrusted, D45, and the id becomes the pinned token verbatim). Tag list ≤ 1000 pages (100000 tags; raised from 100 pages by the `reg-tags-cap` follow-up, §14.1): a later page → `tag list: more than 100000 tags`; all pages' bodies together ≤ 64 MiB → `tag list: larger than 64 MiB in total`; a GitLab response body > 8 MiB → `gitlab api: response larger than 8 MiB` (L1: fail loud, never truncate). A 404 on tag-list page n > 1 → `gitlab api: tag list page {n} not found` (N3). A project or ref `.`/`..` → not found without a request (N5: the URL parser normalises dot segments, also `%2E`). Behaviour changes for existing users accepted (owner Q3/Q4; README "Behaviour changes (M4b-2)"): a one-word comment after a pinned SHA is read as its version (`# TODO` → `unresolved`), and a branch include (`ref: <sha>  # main`) is re-pinned whenever the branch moves, so `--check` can turn red where it passed before | main (M4b-2 review decisions) | server data is untrusted; loud errors over silent truncation |
| D79 | Tag-list caps are configurable resource limits of the user's machine: `[limits]` in the global config (`tag-list-pages`, `tag-list-mib`, `response-mib`), `PIN_TOOLKIT_TAG_LIST_PAGES`/`_MIB`, `PIN_TOOLKIT_RESPONSE_MIB`, and `--tag-list-pages`/`--tag-list-mib`/`--response-mib`; precedence and invalid-value handling as `concurrency`; a repository file that sets `[limits]` is exit 2 (global-only, like `concurrency`). Defaults are the D76/D78 caps (1000 pages, 64 MiB per list, 32 MiB per response), single-sourced in `pin_core::run::Limits::default`. Error texts name the value and the key: `tag list: more than {N} pages (limits.tag-list-pages)`, `tag list: larger than {N} MiB in total (limits.tag-list-mib)`, `tag list: response larger than {N} MiB (limits.response-mib)` (registry); GitLab: `more than {N} pages (limits.tag-list-pages)`, `tag list: larger than {N} MiB in total (limits.tag-list-mib)`, `gitlab api: response larger than {N} MiB (limits.response-mib)`. The resolvers get the caps through `ResolverEnv.limits`; no process-env reads below the binary edge. | owner (reg-tags-cap brief), main, impl-limits-cfg | Resource limits belong to the machine, not to a repository (a repo could otherwise raise its own caps); the same layering as `concurrency` keeps one rule for operators |
| D80 | M4b-3 moved-tag guard (owner Q1, rounds 2–3; §6.10). A pinned reference (image `…@sha256:`, or a component/include SHA with a version comment, D75) whose version now resolves to another id has moved. Class: `exact` = `ver::docker::parse` gives ≥ 3 numeric release parts (`1.2.3`, `v1.2.3`, `1.2.3-alpine`; also `V1.2.3` and a letters-only prefix ending in `-`/`_`, `release-1.2.3`, T13 review L3), else `floating` (`3.20`, `v1`, `latest`, no tag, branches). Action: `block` → `unresolved (tag moved: …)`, nothing written, exit 1; `warn` → re-pinned, `pinned` row with the reason and a stderr warning; `quiet` → re-pinned, `pinned` row whose reason is in JSON only and a `-v` note. Defaults, one constant each in `pin_core::moved`: git exact `block`, image exact `warn`, floating `quiet`. Reason `tag moved: {version} was {old}, now {new}` (ids: 12 hex, `sha256:` kept) + ` — possible supply-chain attack; verify it, then re-run with --accept-moved` / `; re-pinned ({source})` / `; updated to {tag}`; the prefix `tag moved: ` is the machine-readable marker (no new JSON key; `reason` may appear on `pinned`/`updated` rows) | owner, main, planner (M4b-3 plan) | moved git version tags are the tj-actions/changed-files attack (2025); Docker rebuilds even exact tags (Renovate: a digest update), so images warn |
| D81 | Moved-tag settings: `[moved_tags] git_exact, image_exact, floating` = `block`/`warn`/`quiet`; `rules = [{ match = '<regex>', action = "…" }]`, ordered, unanchored regex search over the full reference (images `{host or docker.io}/{api repo}:{tag}`, components `{host}/{project}/{name}@{version}`, includes `{primary}/{project}@{ref}`), the first match beats the class setting; `--accept-moved` turns `block` into `warn` for one run (no env twin). M7 amendment (plan review M1): the full-reference list gains charts, `oci://{host}/{repo}:{version}` (`ChartRef::canonical`, `+` kept), family image, class from the version core before `+` (D96); a bump away from a moved chart tag is blocked too under `moved-tags.image-exact = block` (the D82 amendment). Env `PIN_TOOLKIT_MOVED_{GIT_EXACT,IMAGE_EXACT,FLOATING}`. Repo, env and CLI layers (not global); `rules` replace across layers; an invalid regex is exit 2 (``{file}: moved_tags.rules[i].match: invalid regex `p`: {reason}``). `-v`/`--verbose` and `PIN_TOOLKIT_VERBOSITY=default/verbose` (the projects-policy design's names) show quiet moves as `pin-toolkit: note: {file}:{line}: {reason}`; warnings `pin-toolkit: warning: {file}:{line}: {reason}`; stderr order notes, file errors, warnings; stdout never depends on verbosity. pin-core depends on `regex`. Env values weaker than their default and `--accept-moved` print one stderr warning each, naming the variable or flag (final review L1, §7 as built) | owner (round 2), planner; L1 orchestrator | the owner's setting + allow-list pattern; a per-run force must be deliberate; a CI/CD variable weakens every pipeline unseen, so it is named |
| D82 | Moved tags and `--update`: when the moved component/include's action is `block`, the bump is blocked too: the same `unresolved (tag moved: … — possible supply-chain attack; …)` row as without `--update`, nothing written; `--accept-moved` (block → warn) releases it. Otherwise (`warn`/`quiet`, or accepted) the bump writes the new tag's SHA (no re-pin of the moved tag) and reports `tag moved: …; updated to {tag}` with a warning (a note when the action is `quiet`). A release-age `Blocked` pick with a moved current applies the moved verdict instead of `skipped (release age …)`. Pinned images are never bumped (unchanged), so the verdict applies | planner; final review M1, orchestrator | a moved tag is never silently re-pinned (owner Q1): the candidate may be the attacker's too (tj-actions re-pointed every tag; a new tag can carry a forged tagger date, which `--min-age-days` trusts), and a bump writing it exits 0; a skip would hide the move with exit 0. Rejected: a bump that never blocks (the T7 design: the tj-actions case passed with one warning) |
| D83 | Release dates for GitLab tags (owner Q2, C5; T13 review M1, orchestrator): requested iff `--update` ∧ the current version parses ∧ `min_age_days > 0` ∧ `release_age.releases` (default true), also when every candidate is dated: `GET /projects/:id/releases?order_by=created_at&sort=desc&per_page=100&page=n`, all pages via `x-next-page` under the tag list's `[limits]` caps (D79; page URLs from the base only, no URL from a release followed), memo `(host, project)` with errors, the same host gate, client and credential as the tag list (D37, D45). Release date = max(`created_at`, `released_at`): `released_at` is user-set (backdated historical releases), `created_at` is server-set. A candidate with a release dates as max(tag `created_at`, release date): an annotated tag's `created_at` is the client-set tagger date, so a backdated tag must not outrank a fresh release (M1); a name listed twice gets the max per entry, no rows added (N3). 404 on page 1 = no releases; 403 → `unresolved (releases: not readable (403) — the token needs read access to releases, or set release_age.releases = false)` (L1); other failures `unresolved (releases: …)` | owner, planner (M4b-3 plan; the list rather than one request per tag); main (T13 review M1, L1) | bounded requests per project; the reviewed paging of D76/D78; neither a backdated tag nor a backdated release passes the guard |
| D84 | Still-undated tags: `release_age.undated = "unknown"` (default: `release_age.unknown` decides) or `"commit-date"` (the tag list's `commit.committed_date`, no extra request; author-controlled, hence opt-in). Precedence (T13 review M1, orchestrator): a release present → max(tag `created_at`, release date); else tag `created_at` → commit date (opt-in) → `release_age.unknown`. Env `PIN_TOOLKIT_RELEASE_AGE_RELEASES`, `PIN_TOOLKIT_RELEASE_AGE_UNDATED` | owner Q2, C5; main (M1) | the commit date can make a fresh tag look old |
| D85 | Q3: a pinned SHA's one-word comment that names no tag or branch fails as before, with the reason extended: `{client text} — the comment "# {v}" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line` (only for not-found; `git::REF_NOT_FOUND` is the one source of the client's text) | owner Q3 | loud and self-explaining |
| D86 | Scope: a scalar at `script`/`before_script`/`after_script` (root or one key down, then any number of indices; string or list) is claimed only if it yields helm targets; a target is a positional word whose decoded value starts `oci://` in `helm install\|upgrade\|template\|pull\|fetch\|show\|inspect …`. Command word `helm` or `…/helm` after `NAME=…` assignments and the keywords `! { if then elif else do while until time exec command nohup`. `helm push`, wrapped helm (`docker run … helm`, `sudo`, `env`, `timeout`, `xargs`, `bash -c "…"`), and a chart word that is entirely a variable (`$CHART`) → no target. `oci://` with `$`/backquote anywhere in chart or `--version` → `skipped (templated reference)` (existing text). Orchestrator: accepted; the variable designs' not-resolved notes (VD68) will cover `$CHART` later | owner (orchestrator) | push-only rule; only literal `oci://` is provably OCI; same skip text as components (G1); rejected: "skipped (dynamic)" for `$CHART` (spec wording): `$CHART` may be a repo chart (`bitnami/x`), a row would be noise and wrong; a new "dynamic" text duplicates `templated reference` |
| D87 | Hand-rolled POSIX-subset tokenizer in pin-gitlab-ci `shell.rs` (§F.6): words with shape Plain/Quoted/Complex, operators end commands, comments, redirections dropped, heredoc stops the scalar scan, `$(…)`/`${…}`/backquotes consumed into the word verbatim | planner | spec line 583 (hand-rolled C5 tokenizer); no new dependency; only word boundaries and quoting matter; rejected: `shlex`/`shell-words` crates: new deps, no byte offsets; parsing heredoc bodies: rare, risky |
| D88 | ScalarMap: verified line alignment over the raw scalar content for ALL styles (plain, quoted without escapes, literal and folded blocks, multi-line plain); single-quoted with `''` / double-quoted with `\` → `Unsupported("escaped script item")`; failed alignment → `Unsupported("multi-line script item")`; a chart word that is Complex or crosses a segment → `Unsupported("unsupported shell quoting")`. Plan review M2, orchestrator: accepted WITH three conditions — (a) post-splice YAML re-scan, production fail-closed `unresolved (internal: unsafe chart edit)` (T22); (b) replacement charset `^["']?[A-Za-z0-9._:/@_-]+["']?$`, quotes only as copied from the old token (T22); (c) a generated multi-style corpus (plain, single, double, literal, folded, multi-line plain × LF/CRLF) under the T16 map properties; and (d) a mapped word lies within one segment (T16 planted (c)) | planner; plan review M2 (orchestrator) | most real helm commands are `- \|` blocks with `\` continuations; every segment is checked byte-for-byte, so an edit can only hit bytes equal to the decoded word (refines §14, which allowed single-line raw = decoded only); rejected: §14 literal reading (skip every block scalar): misses the dominant form |
| D89 | Helm flag arity from Helm v3.17.0 source (`cmd/helm/{flags,install,upgrade,template,pull,show}.go`, `pkg/cli/environment.go`; byte-identical in v3.19.0 and v3.22.1, §A.1), one union table (§F.7). `--dry-run` takes a value only via `=` (NoOptDefVal). Short clusters are read per character as pflag does (`-in ns` = `-i -n ns`; plan review L2); `--devel=B` follows pflag `ParseBool` (L3); hidden klog flags stay unknown (fail-safe, L3). An unknown flag directly before an `oci://` word → `skipped (unknown helm flag {f} before the chart)` | planner | an arity error would turn a flag value into a chart (or hide a chart); unknown = say so; rejected: per-subcommand tables: same arity everywhere, more code; guessing unknown flags as boolean: silent wrong edits |
| D90 | Version model: the version is the ref tag (used verbatim, like Helm's URI tag) or the `--version` value; both present and `tag ≠ version` verbatim → `skipped (chart tag {t} and --version {v} differ)` (Helm ≥ 3.18 errors too: it compares its converted ref tag with the raw `--version`, so `:1.1.1_b --version 1.1.1+b` fails in Helm; plan review L1). `--version` is exact iff Masterminds lenient `NewVersion` parses it (Helm then requests tag `tag_of(v)`, no listing). Output keeps the user's form: `--version` form → digest appended to the chart word, version stays in the flag; tag form → `:tag@sha256:…`; tagless → `:<highest stable>@sha256:…`. A digest-only ref without version → `ok`, no request (nothing to verify; as D75 SHA without comment). Never a comment. Requires Helm ≥ 3.18 (plan review H1, orchestrator; owner may veto): from 3.18.0 both written forms are pulled by digest and cross-checked; 3.17.x pulls the tag form by tag and pins only the `@sha256: --version` form, unchecked (§A.1) — the user's form is kept anyway and the README warns | planner; plan review H1 (orchestrator; owner may veto) | spec C5 forms; Helm client.go semantics; idempotent; rejected: always rewriting to tag form: changes the user's style and breaks `--version` scripts sharing a variable |
| D91 | Ranges (`--version` not exact: `~1.2`, `^1`, `>=…`, `1.x`, `*`, hyphen, `\|\|`) → `skipped (version range {v})`, no request, until M8b `ver::semver` | orchestrator | M8b owns `ver::semver` (§10); a second constraint engine now would diverge from H1's; keeps M7 at M size; rejected: resolve now (C5 says "resolved and rewritten"): +≈150 lines + a Masterminds-compatible constraint grammar; orchestrator decision #1: accepted, T28 amends the C5 row |
| D92 | Resolver: `RegistryClient::chart_digest` = authed GET `/v2/{repo}/manifests/{tag}` with the existing `MANIFEST_ACCEPT` (contains the OCI manifest type), body capped by `limits.response-mib` (`manifest: response larger than N MiB (limits.response-mib)`), JSON `config.mediaType` must be `application/vnd.cncf.helm.config.v1+json` (else `not a helm chart: config media type {mt}`; no config → `not a helm chart: {mediaType}`; not JSON → `not a helm chart: manifest is not JSON`); digest = sha256(body); a `docker-content-digest: sha256:` header must agree (`manifest digest mismatch at {path}`). Memo `chart_digest` per `(host, api_repo, tag)`, separate from the image memo. Credentials: the image chain (docker config, PIN_TOOLKIT creds), no `$HELM_REGISTRY_CONFIG` | planner | spec M7 row (Accept, config check); digest of the bytes Helm pulls; one request per chart tag; rejected: HEAD + header only: cannot check the config type; reading Helm's registry.json: new credential source, needs its own security review (orchestrator #8: accepted, README limitation) |
| D93 | Tag list model = Helm `Tags()`: `_`→`+`, strict semver only; automatic picks (tagless, `--update`) use stable versions without build metadata; highest by `ver::docker::compare`. Tagless + `--devel` → `skipped (--devel without --version)`. Tagless pins get no age guard (like a tagless image). They pin the highest stable version WITHOUT build metadata; Helm itself may pick a higher `+build` tag (its `*` constraint keeps build metadata), so "pins what Helm pulls now" holds only when the highest tag has none (plan review nit) | planner | mirrors what Helm would list; build-metadata ties have no precedence order; rejected: Masterminds `*` incl. build metadata: ambiguous order |
| D94 | `--update` bumps exact chart versions, pinned or not (same major unless `--update-major`); candidates `stable_versions(chart_versions(tags))`; `pick_latest_stable`; chart tags carry no dates → the non-Hub image rule: `min_age_days > 0 ∧ pin.release-age-unknown = block` → `skipped (release age unknown ({host}; pin.release-age-unknown = block))`, `allow` → update. Current versions with build metadata or non-semver tags are pinned, not bumped | orchestrator | as D75 for components: Renovate does not read script lines, so pin-toolkit is the only updater; the version stays visible inline; rejected: images' "pinned never bumped" rule: would freeze charts forever |
| D95 | Findings: kind `helm-oci`; `old`/`new` = the chart word as written (quotes kept); `reference` and `ignore` key = `ChartRef::canonical` = `oci://host/repo[:version]` (digest stripped, version = `version_of(tag)` or `--version`, so `:1.1.1_build.5` and `--version 1.1.1+build.5` share one key), stable across pin/update forms, and the M4b-3 moved-tag `full_ref` (D81 gains this format, T28); an `updated` row in the `--version` form carries reason `--version {old} -> {new}` unless a moved-tag note applies: then the moved reason wins (`tag moved: …; updated to {p}` already names the target and carries the `tag moved: ` marker; plan review M1, orchestrator); all Findings built through policy.rs `base`/`with` | planner; plan review M1 (orchestrator) | one row per chart; ignore patterns survive pinning; the version bump is visible; rejected: two rows (chart + version): double counting; synthetic `old` strings: break the `o[span] == old` harness property |
| D96 | Moved tags: Helm ≥ 3.18 FAILS CLOSED when a pinned chart tag moves (`chart reference digest mismatch`; 3.17 pulls the tag form by tag, §A.1). pin-toolkit re-pins (`pinned`, `--check` exit 1). M4b-3 guard: family `Image`, class from the version core before `+` (`MoveClass::of`), so exact = warn (re-pin + notice) by default; full ref `ChartRef::canonical`. Semantics = the component model of `decide_ref` (D82 as amended), not `decide_image`, because charts are bumped when pinned (D94): a bump away from a moved tag writes the new digest with `tag moved: …; updated to {p}` unless the action is block (then `unresolved (tag moved: … — possible supply-chain attack; …)`, nothing written; `--accept-moved` releases it); an age-blocked pick with a moved current gets the moved verdict, never `skipped (release age …)` (plan review M1, orchestrator). A hand/Renovate `--version` edit that keeps the old digest reads as a moved tag — README note. T23 wires it (orchestrator: m4b3 merges first, m7 is rebased onto it, T23 unconditional) | orchestrator; plan review M1 | charts are OCI artifacts on the same registries; one config surface; rejected: own `chart` family defaulting to block (chart versions are meant immutable): new config keys in M4b-3's surface |
| D97 | Pushed in this pipeline (orchestrator decision #6; owner rule: never pin push targets / what the pipeline builds): every literal `oci://` destination of a recognized `helm push` in any script item of the SAME FILE (any job, any order; per file — a push in another file of the pipeline, e.g. `include: local: ci/build.yml`, is not seen: documented gap, plan review M3; a run-level pre-pass over every gitlab-ci file of the run is a possible follow-up) marks the charts directly under it: a pull whose `ChartRef` has the same host and `parent(repo)` == the destination path (exact, tag/digest ignored) → `skipped (pushed in this pipeline)`, no request. Templated destinations (`$…`/backquote) and wrapped pushes (`docker run … helm push`) are ignored — no literal-prefix guessing; documented gap, plus `ignore` advice for charts built in other pipelines (e.g. `0.0.0-SNAPSHOT`, artifactory-examples Ex7) | orchestrator (owner rule) | a pinned self-built chart fails closed on the next rebuild; exact parent match is what `helm push` produces (`dest/<Chart.yaml name>`); rejected: prefix match: over-skips sibling repos; skipping every pull under the host of a templated destination: hides real third-party charts; no detection: breaks the owner rule |
| D98 | Layout: tokenizer/recognizer/map/policy in pin-gitlab-ci (`shell.rs`, `helm_cmd.rs`, `script.rs`, `helm_oci.rs`); chart model and resolver in pin-core (`oci/chart.rs` pure, `oci/chart_decide.rs` gated) | planner | D38 resolvers in core; shell parsing is CI-specific until a second user (helmfile/Makefile) exists; rejected: tokenizer in pin-core now: speculative |
| D99 | Host normalisation (M5e' carry-over; D86–D98 are the M7 decisions above): a host that picks a credential or decides trust is ASCII-lowercased once where it enters (`pin_core::run::normalise_host`: `to_ascii_lowercase`, `:port` kept, no Unicode folding) — `[hosts]` keys at load (two keys equal after lowercasing → config error, exit 2: ``duplicate host in hosts: `{first}` and `{second}` (host names are case-insensitive)``), `--gitlab-host`/`PIN_TOOLKIT_GITLAB_HOST`/`GITLAB_URI`/`CI_SERVER_HOST`/`gitlab-hosts` in `GitlabEnv::from_vars` (after the validity check, so errors echo the value as given), a queried host in `GitlabEnv::{enabled, auth_source}` and `Ctx::gitlab_{resolve,tags,releases}` (component hosts from CI files: client, credential and memo key), the host part of `auths`/`credHelpers` keys and of every registry lookup (`oci::creds::canonical_host`; a repository path after the host keeps its case; within one auth file a lowercase-host key beats a case variant of it in the host step, the repository step and `credHelpers`, as before D99 when case variants never matched — review L2), and the host segment (before the first `/`) of the full reference that moved-tag rules (D81) match (`moved::rule_subject`; path, name and tag as written): a component's host as spelled in the file and an include's configured primary host are both matched lowercased, so a rule cannot be bypassed by the host's spelling — write rules with lowercase hosts (review L3). Image hosts were already lowercase-only (`invalid registry host`); the TLS `ca-file` lookup already was case-insensitive (D74). File text is never rewritten: rows, reasons and written pins keep the file's spelling (`host not enabled: GitLab.Example.com`); the D45 reason keeps its format and names the normalised host. Unchanged: non-ASCII hosts (rejected by `valid_gitlab_host` and the image grammar; a component host is compared as given, e.g. U+212A never matches `k`), a trailing dot (`gitlab.com.` is invalid config and another name in a CI file) | main (host-norm brief) | DNS names are case-insensitive: a case variant of host A is A, so it gets A's credential and nothing else does; one normalisation at the edge instead of scattered `eq_ignore_ascii_case` |
| D100 | Keys registry `pin_core::keys`: `KEYS: &[Key]` (name, env, flags, kind with bounds or values, default, layers, security class, merge rule, `config show` mode, one-line doc), `keys::name::*` constants for every text that names a key, and the default/bound constants the runtime uses (`Limits`, `RetryPolicy`, `GitlabEnv`, concurrency) | main (K plan, decision 1) | pin-core texts (moved, age, gitlab, decide) need key names and defaults live in pin-core; pin-toolkit depends on pin-core, not the reverse. A pin-toolkit registry would leave pin-core with its own literals (two sources) |
| D101 | The registry is data; the renderers (help, show, schema, env parsing) live in pin-toolkit; the README renderer is test-only | K plan | pin-core stays free of CLI/doc concerns; README rendering is a drift check, not a feature (rejected: a `config keys --markdown` subcommand) |
| D102 | Key names per K plan §D.1: kebab-case everywhere; the `[pin]` scalars (`update`, `update-major`, `min-age-days`, `release-age-unknown`, `release-age-releases`, `release-age-undated`; P's names) replace `[update]`/`[release_age]`; `[moved-tags]` with `git-exact`, `image-exact`, `floating`, `rules` replaces `[moved_tags]`; `own` and `[[pin.rules]]` stay with P. No compatibility layer and no rename hints | owner O2, O3, O7 | one rename in one go; renaming only snake → kebab inside the old tables would need a second rename when P lands |
| D103 | Leaf rule: env = `PIN_TOOLKIT_` + SCREAMING(leaf), prefixed by the table for `moved-tags` (`PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT`); flag = `--leaf`, bools `--x`/`--no-x`. Exceptions: env `config.repo-file` → `PIN_TOOLKIT_CONFIG` (`keys::ENV_EXCEPTIONS`); flags of `moved-tags.accept`, `verbosity`, `config.repo-file`, `plugins.<id>.kinds.<kind>`, `plugins.gitlab-ci.image-paths` (`keys::FLAG_EXCEPTIONS`) | K plan, config review M5 | tested as a property; free naming per key drifts |
| D104 | Strict parsing (O6) in every layer: env bools `true`/`false`/`1`/`0` in any ASCII case; enums exact lowercase; file values keep their TOML types; integers through one bounded validator, numeric flags included (parsed as strings, so clap never echoes them and `+5` is rejected; security review L1) | owner O6 | one validator per kind; `yes`/`no`/`on`/`off` existed in no other layer |
| D105 | `concurrency` 1..=256 on every layer; `0` rejected | owner O9 | clamping 0 → 1 silently (pin-core's clamp stays as defence) |
| D106 | `*-env` values: grammar `[A-Za-z_][A-Za-z0-9_]*`, at most 64 characters, no secret prefix (`glpat-`, `gldt-`, `glptt-`, `glrt-`, `gloas-`, `ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`, `dckr_pat_`, `dckr_oat_`; the last two from security review L5); the message never repeats the value. The same rules guard the HM `envName` type and reach the schema (`pattern`, `maxLength`, `x-pin-secret-prefixes`), compared in nix (`hmMatchesSchema`). A host name with a secret prefix is refused too (security review N4) | K plan, config review M1/M6 | a pasted token would be echoed in an error and stay in a world-readable store file (HM writes it before any build-time check); the grammar alone lets `ghp_…` pass |
| D107 | One host-key message for every kind: `invalid host in hosts at line L, column C (expected name[:port])` (no host text, D125) | config review M1 | "GitLab host" was wrong for `helm-repo`/`oci` bindings |
| D108 | Helm alias URL (`plugins.helm.aliases.<name>`): scheme `https`, `http` or `oci`; no userinfo, query, fragment, whitespace or control characters. `http` stays for internal ChartMuseum/Nexus repositories; M8b never sends a credential to an `http` alias URL (§14.1) | main (K decision 6), config review M7 | https/oci only would break internal repositories |
| D109 | `gitlab-host` is global-only (O4). Primary host: `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` > global `gitlab-host` > `GITLAB_URI` > `CI_SERVER_HOST` > `gitlab.com`. In a CI job (`CI_SERVER_HOST` non-empty) the global `gitlab-host` is ignored; if it differs from the host that wins, one stderr warning names both hosts. D37 unchanged | owner O4; main (K decisions 3 and 20, security review M1; the owner may veto the CI rule) | our own explicit setting beats ambient foreign variables; in CI no file may move the job's `GITLAB_TOKEN` away from the CI instance, as before K (the variables design ignores the global config in CI too) |
| D110 | The O5 knobs are `[limits]` keys with self-describing leaves (`http-timeout-secs`, `helper-timeout-secs`, `retry-attempts`, `retry-base-ms`, `retry-cap-ms`, `retry-budget-secs`, `retry-after-max-secs`; bounds and defaults in the registry), env variables, no CLI flags. Fixed with reasons (README Fixed limits): redirect hop limit 10 and the https → non-https refusal, helper output caps, the YAML tab-retry budget, the bound maxima, the Docker Hub API bases | owner O5; main (K decision 2) | one global-only resource table; flags can be added later without a break |
| D111 | The HTTP timeout applies per request in `Net::send` (`Request::timeout_mut`); the helper timeout via `ResolverEnv::creds()` → `Creds::with_helper_timeout` | K plan | covers every request without touching `oci/*` |
| D112 | Help lines are set from `KEYS` with `Command::mut_arg`; the `Opts` doc comments are gone | K plan | `mut_arg` panics on an unknown id: a free drift detector, one text source |
| D113 | Bool flag pairs `--json`/`--no-json`, `--update`/`--no-update`, `--update-major`/`--no-update-major`, `--gitignore`/`--no-gitignore` (clap `overrides_with`, last wins) | config review M4 | the usual `--x`/`--no-x` convention |
| D114 | `config check [--global\|--repo] FILE`: default `--repo`, offline, no env or CLI layer, prints `{file}: ok`; the same parse functions and messages as a run (`config file not found: {file}` included). `config check` and `config schema` reject run-only flags (`--only`/`--skip`) like the other subcommands | main (K decisions 7, 18, 19) | the repository file is what users edit most; a separate validator would be a second error path |
| D115 | Schema structure from schemars derives (workspace dependency); metadata patched from the registry: `description`, `default`, `minimum`/`maximum`, `enum`, `pattern`, `maxLength`, `x-pin-env`, `x-pin-flags`, `x-pin-layers`, `x-pin-class`, `x-pin-merge`, `x-pin-secret-prefixes` | main (K decision 4) | serde types are the truth for structure (`deny_unknown_fields`, tagged hosts), the registry for bounds: no second copy of either |
| D116 | Schemas committed at `crates/pin-toolkit/schemas/{global,repo}.schema.json` (inside the crane fileset) and drift-tested; README documents `#:schema https://raw.githubusercontent.com/GRBurst/pin-toolkit/v<version>/crates/pin-toolkit/schemas/repo.schema.json` and `pin-toolkit config schema --repo` offline; no versioned `$id` | owner O10; main (K decision 5) | a root `schemas/` is outside the crane fileset; a versioned `$id` churns on every release |
| D117 | `config show` prints TOML: values via `toml::Value`, key segments quoted when not bare, meta values (`config.*`, `moved-tags.accept`, `verbosity`) as `# key = value` comments, the origin as a `  # origin` suffix; control characters escaped | config review M2 | a copied line works in a file; a separate `--toml` mode would be two formats |
| D118 | README drift tests and the old-name guard are cargo tests reading `../../README.md` and `../../nix/*.nix`; the crane fileset (`nix/common.nix`) has `../README.md` and `../nix` | main (K decisions 8, 13) | they run in `nix flake check` too, non-vacuously; cost: README and nix edits rebuild the crane test derivation |
| D119 | HM module: typed options for the closed global set, no `freeformType`; `config check --global` at build when the build platform can run the binary; names, bounds, enums and the `*-env` rules compared with the committed global schema in nix | main (K decision 9), config review M6 | typos fail at evaluation; the build-time check replaces what `freeformType` gave |
| D120 | Helm `values` and `helmfile` option tables removed until M8 (using them is an unknown-field error); `aliases` typed. Their meaning stays recorded in §4 (H3, H4) | owner O8 | no key without an effect |
| D121 | The version pre-pass runs first, before the global-only pre-pass | K plan (config review L1) | an unsupported version should not be reported as a global-only key |
| D122 | Old-name guard: a literal pattern list (K plan §D.6) over production sources (up to the first column-0 `#[cfg(test)]`), `nix/*.nix` and README.md; Rust identifiers are not matched | K plan (plan review H1) | catches stragglers and M7 texts at merge time |
| D123 | `--help` ends with a short security notice: GitLab tokens per host (primary, `CI_SERVER_HOST`, a `[hosts]` binding), registry logins per stored host (docker credential chain, `DOCKERHUB_*` → Docker Hub, `GITHUB_TOKEN` → ghcr.io; also to the token service that host names), everything else anonymous; it links README `#security` | config review H4, plan review H2 | users read `--help` first |
| D124 | TOML errors of every config file (global, repository, later group) read `{message} at line L, column C`, never toml's source excerpt; the text is escaped | main (K decision 12) | the excerpt can hold a token pasted under a typo'd key; repository files are printed in CI logs as well; one rule |
| D125 | Echo rule: configuration messages may name keys, plugin and kind ids (only when shaped `[a-z0-9-]{1,32}` and without a secret prefix such as `glpat-`, K final review N1), helm alias names and host keys that passed validation, the expected type or bound, and the position (file line, env variable, flag); they never print a value from a file, an env variable or a flag (`{name}: expected true, false, 1 or 0`; `concurrency: expected an integer from 1 to 256`; a regex error kind without the pattern; `invalid glob in plugins.{id}.files: {why}`) | main (K decisions 14, 16–19) | names locate the problem; a value may be a pasted secret, and CI logs are widely readable |
| D126 | Control characters are rejected in every key and string value of both config files (`{key path}: control characters are not allowed`) and in alias URLs; `config show`, TOML error texts and the unknown-variable warning escape them | main (K decision 20, security review L2; K.T19b) | a line break would forge lines in `config show`, stderr and CI logs |
| D127 | No `[hosts]` binding (`token-env`, `username-env`, `password-env`) may name a job-scoped CI secret: `CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`, `CI_DEPENDENCY_PROXY_PASSWORD`, `CI_DEPLOY_PASSWORD` (exit 2, the message names the key) | main (K decisions 20 L3 and 21 b) | those secrets belong to the CI instance only (D37) |
| D128 | Weakening warnings compare with the lower layers: for every guard key (`Key::guard`: class P, and `pin.release-age-releases` (class L); with an env or CLI layer) one `pin-toolkit: warning: {VAR or --flag} weakens {key} below the defaults and config files` when the winning env or CLI value is weaker than what defaults + global + repository give; the source that won is named, the value never. Weaker: a lower `min-age-days`; `allow` below `block`; `quiet` < `warn` < `block`; `--accept-moved`; `release-age-releases = false` over `true` while `min-age-days` > 0 (K final review L3: without release dates a backdated annotated tag passes, and under `allow` + `unknown` an undated tag); `release-age-undated = "commit-date"` under `release-age-unknown = "block"` and `"unknown"` under `"allow"`, only when the (`release-age-unknown`, `release-age-undated`) pair is weaker overall too, ranked (`allow`, `unknown`) < (any, `commit-date`) < (`block`, `unknown`) (K final review L2: `block` + `commit-date` over the defaults is stronger). Replaces "weaker than the default" (M4b-3 final review L1) | main (K decision 21 a) | a CI variable that undoes a reviewed repository setting is exactly the case to name; values are not echoed (D125) |
| D129 | `--only`/`PIN_TOOLKIT_ONLY` naming a plugin with `plugins.<id>.run = false`: one stderr note `plugin {id} is named by --only/PIN_TOOLKIT_ONLY but plugins.{id}.run = false: nothing ran for it`; exit code unchanged; `--only` still does not override `run` | main (K decision 21 c; docs review N4) | a silent no-op looked like success |
| D130 | Defaults printed where they are not rendered from the registry — the runtime fold through `config show`, README `key = value  # default` lines, the `(default …)` texts of the HM options — are compared with `KEYS` by `defaults_match_registry` | main (K decision 21 f) | the fold's literals (`json`, `walk.gitignore`, `[pin]`, `moved-tags`) have no `keys::DEFAULT_*` constant yet (V/P `defaults.rs`) |
| D131 | `--no-config`, `--config` or `PIN_TOOLKIT_CONFIG` bypassing an existing `<root>/.pin-toolkit.toml`: one stderr warning per run `pin-toolkit: warning: {source} bypasses {file}`, with ` and weakens {key}, …` for every guard key (D128) for which the folded files (global + replacement, or none) are weaker than global + the committed file; `{source}` is the one that chose (`--no-config`, else `--config`, else the variable); names only; the same file named explicitly bypasses nothing; a committed file that does not parse adds no keys and is not fatal | main (K final review L1) | a CI variable that swaps the reviewed repository file undoes its guards unseen, the case D128 names for single keys |
| D132 | New crate `crates/pin-helm` (lib, pin-core `oci`+`yaml`); pin-toolkit feature `helm = ["dep:pin-helm"]`; `default = ["gitlab-ci", "helm"]` | §6.1 one crate per plugin; default = all built plugins; the nix default package (Cachix) = all features | helm code in pin-gitlab-ci (plugins never depend on each other, §5.1); non-default feature (spec default = all; HM `enable` defaults true) |
| D133 | Compiled kinds: `values-image` only; KNOWN keeps all three helm kinds | `--kind helm:chart-dependency=…` and config stay valid for a larger build (known.rs contract) | stub kinds without effect (O8: no key/kind without an effect) |
| D134 | Default files: `**/values.yaml`, `**/values.yml`, `**/values[-.]*.yaml`, `**/values[-.]*.yml`; no Chart.yaml-sibling requirement; Chart.yaml/requirements/helmfile globs arrive with M8b/M8c | values files outside chart dirs are common (helmfile, Argo, umbrella overrides); `scan` is pure on text (cannot look at siblings); Renovate parity | the full §4 list now (claims files no kind reads, widens the conflict surface); Chart.yaml-sibling filter (needs FS access in scan, misses env values files) |
| D135 | gitlab-ci/helm overlap (`.gitlab/ci/values.yml`, `values.gitlab-ci.yml`) follows D39 unchanged: walked → per-file error under the first claimant (gitlab-ci), exit 2; explicit → exit 2 before the run; fix via `plugins.<id>.files` | one file = one plugin (§5.1); the rule exists and is now tested with two real plugins | a precedence rule (silent choice of semantics) |
| D136 | H2: a non-null string scalar whose last path key matches `/image$/i` (ASCII, byte-based), any depth/document/sequence; the value must parse with a tag (`ImageRef.tag.is_some()`), else `skipped (no tag; the chart may supply it)` (tagless and digest-only alike; exact text, orchestrator decision on §L item 7); an image-key scalar inside an image map without `repository` is D153; otherwise exactly C1 (`pin_inline_image`) | values are template inputs: `image: nginx` is often completed by a sibling `tag` or `.Chart.AppVersion`; pinning `nginx@sha256:<latest>` would render `nginx@sha256:…:1.2` | C1's tagless → `latest` pin (breaks composed templates); Renovate's sibling-tag completion (template shape unknown) |
| D137 | H3: a mapping under an image key with a non-empty `repository`; fields `registry`, `repository`, `tag`, `version`, `digest`, `sha`, `imageDigest`, first of each; tag field = `tag` if present else `version`; reference = `{registry}/{repository}` (registry non-empty) else `{repository}`, then `:{tag}` and `@{digest}` (non-null `digest`; a 64-hex `sha` as `@sha256:{sha}`, D146) | what bitnami-style templates render (`printf "%s/%s:%s"`); `tag ?? version` = Renovate | requiring tag/version for recognition (silently drops appVersion maps; we report `skipped (no tag; the chart may supply it)`) |
| D138 | Each map resolves against its own registry, never against `global.imageRegistry`; changed by T20 review L2: when the file sets a non-empty top-level `global.imageRegistry` (any document; a templated/alias/tagged value counts), a map without its own non-empty `registry` → `skipped (global.imageRegistry set)`; maps with a `registry` (e.g. `docker.io`, the bitnami default) and image strings are unaffected; README says so | pull-through mirrors keep digests; umbrella/global overrides are per environment and outside the file's own meaning; but a registry-less map under a global registry deploys from it (bitnami-common), where a virtual repository (local + Docker Hub remote) may resolve the pinned Docker Hub digest to an attacker's image (dependency confusion, L2) | skip every map when set (punishes maps that name their registry); resolve against the global registry (wrong for environments that don't set it) |
| D139 | Written tag values are always quoted: Plain → `"…"`, Single/Double keep their quote; digest tokens keep Single/Double, Plain/null → bare `sha256:<d>`; `sha` tokens (bare hex, D146) keep Single/Double, Plain/null → `"<hex>"` (an all-digit hex is a YAML number) | spec literal `tag: "1.2.3@sha256:<d>"`; Helm renders an unquoted `1.20` as float `1.2`; `sha256:<hex>` is a plain string | keep Plain for tags (float trap on numeric tags) |
| D140 | A block `digest:` null is filled by inserting ` sha256:<d>` (a block `sha:` null: ` "<hex>"`, D146) at `ScalarRef::insert_at` (byte after the `:`); never a splice at an empty span; a flow-mapping null digest → `skipped (empty digest key in flow mapping)` | §14.1 L3; the parser span quirks belong to core §6.9 | plugin-side offset arithmetic on the marker span (core knowledge leaks); inserting into flow mappings (separator/spacing cases, rare) |
| D141 | helm scans with `mask_templates: true`; core fixes: `{{` in a comment opens no mask (approximate per-line comment detection with quote tracking), a masked-empty block value is `templated`; a `"}}"` inside a template string stays a `ScanError` (loud) and is documented | §6.9 masking limits named for M8a; silent loss of targets is the worse failure | no masking for values (unquoted `{{ }}` mis-parses silently as flow maps); a Go-template tokenizer (M8c may need it; out of scope) |
| D142 | `plugins.helm.values.tag-digest`: bool, default `true`, repo layer only, merge last, no env/flag; `false` → maps without digest key and without a tag digest are `skipped (no digest key)` without a request; it never removes or blocks re-pinning an existing tag digest | O2 opt-out is a property of the repo's charts, not of a run; a pinned `tag@digest` must keep being checked for moves | env/CLI layers (no run-level need, more drift surface); skipping tag-pinned maps (hides moved digests) |
| D143 | `Selection` gains `pub tag_digest: bool` (`From<KindSet>` → true) | options reach `scan_selected` only through `Selection`; `image_paths` precedent | a generic options map in core (stringly; toml in core) |
| D144 | H3 row: `line` = repository line; `reference` = `old` = composed reference as written (skipped maps: `compose_partial` of the parts present, D154); `new` = composed new reference; `ignore_key` = composed reference | one stable anchor per map (also for skipped no-tag maps); ignore patterns read like image refs | tag line (absent for no-tag rows) |
| D145 | Skip precedence (first match), H3: `templated` → `alias or tag` → `anchored value` → `merge key` → `duplicate key` → `block scalar` → `multi-line scalar` → `unsupported digest key: imageDigest` → `several digest keys` → `sha is not 64 lowercase hex` → `no tag; the chart may supply it` → `digest in tag and digest key` → `empty digest key in flow mapping` → `no digest key` → `global.imageRegistry set` → `unparseable reference`; H2: `templated` → `duplicate key` → `block scalar` → `multi-line scalar` → `image map without repository key` → `unparseable reference` → `no tag; the chart may supply it` → `escaped characters` (pin-core `pin_inline_image`, T20 review M3) (§F.7) | the most actionable reason first; deterministic rows | per-field reasons (several rows per map) |
| D146 | (review H4, main's option (b), 2026-11-19; supersedes the orchestrator's earlier "8. CHANGED") `sha` is a digest key in BARE-HEX form (`DigestForm::BareHex`; kube-prometheus-stack renders `@sha256:{{ .sha }}`): null/empty → filled with the 64 hex (Single/Double kept, Plain/null → `"<hex>"`), tag unchanged; non-empty `^[0-9a-f]{64}$` → the current digest `sha256:<hex>`, checked/updated like `digest:`, written back bare; any other value → `skipped (sha is not 64 lowercase hex)`; `digest` and `sha` both → `skipped (several digest keys)`; `imageDigest` (any value) → `skipped (unsupported digest key: imageDigest)`; any digest key (null or not) and a tag digest → `skipped (digest in tag and digest key)` (never `@sha256` in the tag next to a digest key) | the chart's designed digest slot; the tag form breaks it: prometheus-operator semver-parses the CR `version` taken from `.tag` (alertmanager/prometheus), `v0.35.0@sha256:…` fails reconcile; `imageDigest` formats vary per chart; an empty digest key plus a stale tag digest would render `tag@old@sha256:new` | (a) spec "later": skip every `sha` (kube-prometheus-stack stays unpinned); (c) tag form next to an empty `sha` + README warning (breaks exactly that chart) |
| D147 | `run::pin_file` validates each finding's own splices: bounds/char boundary → `unresolved (internal: invalid edit)`, self-overlap → `unresolved (internal: overlapping edits)` | §14.1 "Before M8"; a second plugin must not be able to panic `apply` or corrupt a file | `debug_assert` only (release writes garbage) |
| D148 | Charset guard on every written H3 value: tag `^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$` (Docker tag grammar), digest `^sha256:[0-9a-f]{64}$`, sha `^[0-9a-f]{64}$`; else `unresolved (internal: unsafe edit)` | registry text reaches a file only through a checked charset (M7 L7 precedent); quoting is then always safe | trusting `pick_latest_stable`/registry headers |
| D149 | The "known, not built" witness in tests moves to `github-actions` (T1, refactor first) | helm becomes built; the behaviour under test is unchanged | deleting the tests (loses coverage) |
| D150 | nix: no new nix code; checks follow the Cargo feature set; `trimmed` expectation, two-plugin order assertion, d38/feature-matrix lists | `nix/plugins.nix` derives plugins from Cargo (single source of truth) | per-plugin nix code |
| D151 | No new credential source: values images use the existing per-host OCI chain; security checkpoint T20 | §7.3 | — |
| D152 | (review H3) A field to be written (tag field, `digest`/`sha` token) whose anchor has an alias anywhere in the scan → `skipped (anchored value)`; an H3 map containing a `<<` merge key → `skipped (merge key)`; an image map whose own mapping anchor has an alias (`<<: *img` elsewhere would inherit the written tag/digest; a plain `*img` too, fail-safe) → `skipped (anchored value)`, via one pin-core field `ScalarRef::parent_anchor` (T11); an anchored field without alias is written (anchor kept); an implicit null with an anchor (`digest: &d`, `sha: &s`: empty span at the properties, `insert_at = None`) has no insertion point → `anchored value` with or without alias; H2 strings unaffected | pinning `tag: &v "1.4.2"` would rewrite every `*v` user (`org/worker:1.4.2@sha256:<app>` → ImagePullBackOff); merged fields may be inherited, so `compose` may name another image | rewriting the alias users too (their maps may name other repositories); ignoring anchors (silent breakage) |
| D153 | (review M3) An image-key scalar whose parent mapping has a `tag`/`version`/`digest`/`sha`/`imageDigest` sibling and no non-empty `repository` → `skipped (image map without repository key)` (ingress-nginx `controller.image: {image: ingress-nginx/controller, tag, digest}`) | the row tells the truth (not "no tag" next to a sibling `tag`); its registry lives elsewhere (`global.image.registry`) | composing `image` as the repository (host would default to docker.io, wrong digest); no row (hides a moved digest) |
| D154 | (review M4) `Skip` rows: `reference` = the decoded value (cut at the first line break) or the composition of the map parts present (`compose_partial`); `old` = the token as written; `ignore_key` = `reference`; a masked-empty value's reference is the template text after the `:` | ignore patterns match image refs (C1 rows use the decoded value); quotes must not defeat `ignore` | the raw token (`ignore = ["nginx"]` could not silence `image: "nginx"`) |
| D155 | (review M7) helm on by default is a documented behaviour change: README **Behaviour changes (M8a).** paragraph + spec note; opt-outs `[plugins.helm] run = false`, `--skip helm`, `kinds = { values-image = false }`, `files`/`ignore` | `--check` turns red on `values*.yaml` (vendored subcharts included) after an upgrade | silent enablement (D78 precedent requires the call-out) |
| D156 | `crates/pin-toolkit/src/defaults.rs` holds typed views `JSON`, `GITIGNORE`, `CONCURRENCY`, `VERBOSITY`, `HELM_VALUES_TAG_DIGEST` and the non-key data `PLUGINS`; each view equals its registry row (unit test `views_equal_registry`); no `GITLAB_HOST` view: its only reader is pin-core (`keys::DEFAULT_GITLAB_HOST`), and P §17 allows no unread constant (review L10) | PD65: registry rows stay the source; one module for every toolkit default (owner) | `DEFAULT_*` constants for every key in pin_core::keys — K F.1 did not add them for these keys and PD65 allows literals + equality test |
| D157 | `PluginDefaults { id, run, files }` only; helm `files` = the four D134 values globs | P §17: fields land with the milestone that reads them (`follow`, `check_upstream`, `api_*` later); P §7.1 shows helm `&[]` because it predates M8a (gap noted) | all sketch fields now — unused fields with guessed values |
| D158 | `PluginMeta::default_files`, `pin_gitlab_ci::DEFAULT_FILES`, `pin_helm::DEFAULT_FILES` deleted; glob-table tests move to `defaults` | P §7.2 "plugins contribute no defaults"; one source; the type checker rejects any reader left | keep consts and re-export — two sources, drift |
| D159 | `PIN`, `MOVED_*`, `Default` removals on `UpdatePolicy`/`AgePolicy`/`MovedSpec`, `KindSpec::default_on` stay for M-C | P §17 assigns them to M-C (policy types, `RULES`); doing them now is throwaway work | moving them now — needs `BaseSettings`/`RULES` that do not exist |
| D160 | README `<!-- defaults:begin -->` block under `### config show` = exact `config show` stdout (fresh repo, empty env, default build); tests/readme_defaults.rs compares, cfg default features | P §7.3; PT-D1; a real run, not a re-rendering | rendering the block from `defaults.rs` — would not test `config show` |
| D161 | project(f) = innermost ancestor of f's dir with a `.git` entry (memoised per dir), else loose root (cwd if the cwd is loose and f under it; else walk base / explicit file's parent); `rel` relative to project(f); dedup keeps the longer `rel` with its project | P §5.1; per-file, so walked and explicit files agree; no change to the walker | recording roots during the walk — needs walker hooks, same result |
| D162 | `Process::git_ceiling` (test seam, `None` in `from_os`): `.git` lookups never test the ceiling or above | integration tests live under this repository (never `/tmp`), so a loose folder is otherwise impossible; not reachable from argv/env | honouring `GIT_CEILING_DIRECTORIES` — a user-visible feature nobody asked for; unit-only loose tests — PT-P1/PT-P12 are integration scenarios |
| D163 | config split: `load_run` (global, env, CLI, `--config`/`PIN_TOOLKIT_CONFIG` file: all fatal) + `load_project` (repo file → `ErrorEntry`); `config show`/`plugins`/`config check` keep `load_sources` (cwd project, fatal, no walk) | P §5.8 (global/env/CLI fatal), §6.6; a named file is a CLI/env argument and replaces every project's file (PD12) — one bad file would fail every project anyway | named-file errors per project — N identical errors for one CLI mistake (open item L3) |
| D164 | run-level settings (`json`, `concurrency`, `limits`, `hosts`, `gitlab-host`, `verbosity`, flags) from `run.eff()`; one `ResolverEnv` (from_vars early as today) whose `gitlab.hosts` = ∪ projects' `gitlab-hosts`; per project `Ctx::set_project(update, moved, hosts)` | these keys are repo-forbidden, so all projects agree; P §5.9 shared clients, per-project gating; credentials unchanged | a `Ctx` per project — loses the shared memo/clients (PD6) |
| D165 | start project = project of the cwd (= of the root with `--repo-root`), loaded before the walk and always collected; its `walk.gitignore` (run-level value if its config failed) walks every base; collected = {start} ∪ {project(f) : f input} | P §5.3 (one start value), today's single walk value; a broken cwd config is still reported | per-base start projects for explicit dirs — needs per-input walk values; open item L2 |
| D166 | reported projects (JSON `projects`, human lines, "more than one project") = collected projects with ≥ 1 routed file or a config error | keeps one-repo runs with nested clones/submodules lacking CI files (and `--check ../other`) byte-identical; group runs list only repos with work | every collected project — noisy (30 lines for 30 repos), breaks `explicit_dir_outside_the_git_root`; open item L1 |
| D167 | pin-core `Report.projects: Option<Vec<ProjectReport>>`, skipped when `None`; the toolkit always sets `Some` (possibly empty); `group_files` `[]` until M-G; `repo_file` = the file read or failed (named file with `--config`, `null` with `--no-config`/none) | P §5.6 "always present" for the toolkit; plugin-crate drivers and core tests unchanged; one snapshot change | non-optional `Vec` — two snapshot churns (`[]` then filled) |
| D168 | a project's config error (repo file, or `enable` failure from it) = `ErrorEntry { file, line: None, message }` recorded once, under the first id of the union of plans (else the run plan's; none → today's `Fatal`); its project gets no routes | P §5.8; stderr line byte-identical to today's fatal line; same home as walk errors | a new top-level `config_errors` JSON field — P says "JSON as today's per-file errors"; open item L4 for the plugin choice |
| D169 | plan notices, `repo_bypassed`, `guard_weakened` computed per collected project, printed once each (dedup by text, project order) | P §5.10; one line per fact | per project — duplicate lines |
| D170 | rows of all projects merged by `Report::absorb`: stable sort by `file` display, summaries/follow-ups recomputed | P §5.6 "one flat list sorted by display as today"; one project → identity | concatenation in project order — not today's order across projects |
| D171 | walk errors, routing conflicts unchanged in text and home (first union id) | no behaviour change for one project | per-project error homes — invisible difference, more code |
| D172 | gitignore warning: `pin-toolkit: warning: project {display}: walk.gitignore = {v} from its config does not apply in a run started in {start display}; run inside it`, after the walk warnings, for each collected `Ok` project ≠ start whose folded value differs | P §5.3 text verbatim; M-O will classify it (`config`) | re-walk (PD4 rejects) |
| D173 | helm needs no project-specific code: `Selection`, globs and `values.tag-digest` come from each project's plan; guarded by M-P.T14 | P predates M8a; the generic per-project plan covers every plugin | helm-specific design rows — nothing helm-specific to decide |
| D174 | README documents projects with a behaviour-change note (R1); spec §6.3–§6.5/§7.1/§14.1 amended per P §18 | R1 mitigation; P §18 | release-note file — repo has none |
| D175 | With `project_hosts = Some(_)`, `Ctx::gitlab_resolve`/`gitlab_tags`/`gitlab_releases` refuse a host the current project has not enabled with today's `gitlab: no client for {host}`, before the memo lookup (review M1) | the union (T9) gives clients for every project's hosts; the gate belongs at the D38 boundary, so a future plugin path that forgets `gitlab_enabled` cannot reach another project's host or memo entry; P §5.9 "`Ctx::gitlab_enabled` checks it" stays true | relying on each call site (grep evidence only) — one forgotten check leaks lookups to a host another project enabled |
| D176 | JSON `plugins` keys and the walk/config-error home = the plan ids of the start project ∪ the projects with ≥ 1 route (`compiled()` order); empty → the run plan's ids (review M3) | a one-repo run with an unreported nested clone keeps today's `plugins` keys (Invariant "only `projects` changes", D46); a lone config error still lists every enabled plugin | every collected project — a vendored README-only clone adds `helm` to a run that disabled it |
| D177 | Nested and loose projects run under their own folded policy (`[pin]` incl. `min-age-days`, `release-age-*`, `update-major`; `[moved-tags]`); a project with ≥ 1 route whose guard keys (`GUARD_CHECKS` = the registry's `guard` keys: `pin.min-age-days`, `pin.release-age-{unknown,releases,undated}`, `moved-tags.{git-exact,image-exact,floating,accept}`) are weaker than the start project's gets one stderr warning naming its display and the keys, never a value (orchestrator decision M4(a)); `update-major` is no registry guard key and is not compared (open question Q2) | owner rule "every git repo is its own project"; the user sees when a vendored repo pins more loosely than the repo they ran in; same judgement as `repo_bypassed`; D125 forbids values | superproject guards as a floor for nested projects — contradicts the owner rule; silent — review M4 exposure unacknowledged |
| D178 | A loose root's `.pin-toolkit.toml` (no `.git` at the root) is read only when the current user owns it (Unix `MetadataExt::uid() == rustix::process::geteuid()`; non-Unix: read); else ignored with `pin-toolkit: warning: {display}: not owned by you or root; ignored (a config file is read only if you or root own it, or own the .git entry of its folder)`; seam `Process::owner_check` (`from_os` → `None`); a `.git` entry spares its folder only when you or root own it (D182), root-owned files are accepted, named and global files are never checked; applies to every loose root (loose cwd, loose walk base, an explicit file's folder) (orchestrator decision M4(b)); amended by D182 (a `.git` entry spares its folder only when the current user or root owns it; root-owned files pass; one open handle) | another user's file in a shared folder (`/tmp/.pin-toolkit.toml`) can otherwise set `gitlab-hosts` (class `Leak`) and weaken guards; the predicate is the owner half of P §6.4, which M-G reuses and hardens (symlink refusal, config error); `rustix` is already in Cargo.lock and gives `geteuid` without `unsafe` (D72) | `libc::geteuid` — `unsafe`, D72; `/proc/self` owner — Linux only, aarch64-darwin is a flake target; `$HOME`'s owner — a proxy that is wrong under sudo or a shared HOME; a config error now — main chose "ignore with a warning" for M-P |
| D179 | A nested project with a broken or future-version config makes the run exit 2 even when it holds no CI file (P §5.8; orchestrator decision M5); hatches: `.ignore` (always), `.gitignore` (git repo, `walk.gitignore` on); `--skip` is no hatch | the owner prefers loud failures; a silent skip would hide a config the user may rely on in that repo | loading a project's config only when some glob claims one of its files — quieter, but a config error then depends on file names |
| D180 | `prepare` compiles each project's `MovedPolicy` and stores it in `Prepared`; a failure is that project's config error (T10), never a `Fatal` inside the run loop (review L1) | D43/P §5.8: no fatal after requests or writes | compiling in the loop — a mid-run `Fatal` after other projects wrote files |
| D181 | The run plan `enable(&run.eff(), mode)?` is built before any project and is the only place CLI/env plugin-selection errors (`--only`/`--skip`/unbuilt) arise — fatal once; a project's `enable` error can only come from its own file (review L9) | one CLI mistake, one line, not N copies attributed to repo files | per-project enable errors for CLI input — misattributed, repeated |
| D182 | (T11 review M1, L1; orchestrator decision 2026-11-20; amends D178) A `.git` entry spares its folder's `.pin-toolkit.toml` from the owner check only when the entry itself (`lstat`) is owned by the current user or root; the owner check accepts root-owned files; the repo file is opened once, the owner taken from the open handle (`fstat`, `config::owner_of(&File)`) and the same handle read; seam `Process::owner_check: Option<fn(&Path) -> config::Owner>` | anyone can `mkdir /tmp/.git` (git's `safe.directory`, CVE-2022-24765); no non-root user can plant a root-owned file, and container/CI checkouts are often root's; check-then-read by path is a TOCTOU race M-G would inherit | `.git` presence alone (M1 bypass); following a `.git` symlink (another user's link to the user's own `.git` would pass); the current user only (breaks root-owned checkouts) |
| D183 | M-C plans only the remainder of A.2; M4b-3/K renames are not redone | already built and tested | re-implementing: churn |
| D184 | `pin_core::registry_host` holds `canonical_host` (moved verbatim), `HostName`, `PUBLIC_*`, `SHARED_SAAS_HOSTS`; defaults.rs re-exports | pin-core trust code reads them; pin-core cannot depend on the toolkit | consts only in defaults.rs: unreachable from pin-core |
| D185 | `Style {Digest, Off}` (non_exhaustive); `version` rejected by the normal unknown-value path | §8.7 styles excluded; M-V adds it | a reserved-word error: text not in the design |
| D186 | `where` accepts literal/variable/variable-part; every M-C row is `Where::Literal`; `input-default`/`recipe` reserved error | P types; V adds variable rows | rejecting variable values now: config breaks at V |
| D187 | key = (rank, n, k, index), ranks Default 0, Repo 1, Env 2, Cli 3 (M-G inserts groups); each layer's scalars are a selector-less rule at its rank | closest layer first (PT-C6) | folding base before rules: cli `--update` would lose to repo rules |
| D188 | labels fixed at fold: `defaults`, `pin in repo`, `pin.rules[{i}] in repo` (i = the rule's index in its file as written, 0-based, as in parse errors, D202; amended: T40 M2, was the `config show` index), cli `--pin {arg}`; `Decision.rule` = label of the last style setter; `config show` keeps the precedence order and marks each element `# repo pin.rules[{i}]` | P §8.4; final review M2 | show index: one notation, two numberings (errors by file, labels and warnings by show) |
| D189 | `BaseSettings {style, update: UpdatePolicy}` | decide_* already consume `UpdatePolicy` | P's flat fields: duplicate struct + conversion |
| D190 | `Trust` pure, `ours(l, derived)`; memo (`tokio::sync::OnceCell`) per project in `Ctx` | async fill, reset per project | `OnceLock` in `Trust`: sync, shared Arc |
| D191 | registry entries match `Registry` locations only; `gitlab_server` only `GitLabProject` | P §11.3 doc comment | cross-matching: a registry entry would own GitLab projects |
| D191 amended: Lane A review M3 | `pin.own` entries (`Trust.own_extra`) also match `GitLabProject` locations (`RegistryPrefix::matches_project`: host/port rule as for registries, project path compared ASCII-lowercased), so a component/include on a repository-added host can be `own` (never ours); `trusted-registries`, the derived path and `gitlab_registry` stay registry-only | P §8.3 l.1127–1129 ("lists the host in `pin.own`", PD45); §11.3 `own ⇔ ours ∨ own_extra matches` | registry-only `pin.own` (P §8.3 amended at T41): the documented remedy would be impossible |
| D192 | `gitlab_registry` host = host of the derived path; never a public host; off on gitlab.com | PD55, public guard | CI_REGISTRY separately: same host in CI |
| D193 | `gitlab_server` = origin host iff ¬shared SaaS ∧ (primary ∨ bound by token-env/registry); no origin → None | P5-5, P8.1-4; V §6.5 fallback is V's | primary fallback now: needs V's `gitlab_explicit` |
| D194 | `whose` computed only if `needs_whose(plugin, kind)`; offline match first; derived only for unmatched Registry locations | no request/warning without whose rules → zero snapshot change | always compute: requests and warnings for every run |
| D195 | `derive_own_path` pure; order: no origin, invalid path, step 1, 2, 2b, switch off (note), not built (note, D213), not primary/bound (warning), host not allowed (note), path not covered (note), ask (`Ask.addr` = the configured address, D211) | satisfies PT-C12/C22/C25 together | bound before switch: warns users who never opted in |
| D196 | `Redirects::Never` + one-off `GitLabClient::remote_read` per ask; 3xx → `project moved`; named CREDS exception | VD75/VD76; core keeps D71 | reuse core client: follows same-origin redirects |
| D197 | trust lines collected in `Ctx`, printed by the toolkit after each project (texts §D) | pin-core never prints | printing in pin-core |
| D198 | transitional `Policy::uniform` + `Ctx.update` through Lane A, removed in T30; `Ctx::new` test-support; `for_tests()` ctors | ~70 test callers unchanged; PD16 | changing all callers at once: huge diff |
| D199 | `--pin` and `--trusted-registry` are plain `String` args parsed in `cli::layer` like `parse_kind`: fixed-text `Fatal` (exit 2, stdout empty, the value never echoed); only the `pin.rules` row carries `--pin` (FLAG_EXCEPTIONS), `pin.style` has no flag | clap `value_parser` errors print `invalid value '<v>'`, possibly a pasted token (K D125, review H3); `command()` `mut_arg`s per row, so one flag documents one row (review M1) | clap `value_parser`: echoes the value; `--pin` on both rows: the later row's help wins and `help_states_registry_defaults` fails |
| D200 | show order `pin.style`, six scalars, `pin.own`, `pin.rules` (ONE inline array, L2) | TOML round-trip (P8.2-4, `show_is_toml`) | P's `pin.rules[i] = …` lines: not TOML |
| D201 | trust lines after `# verbosity`: `trusted-registries`, `trust-gitlab-registry`, `own-path-api`; `# remote-read-hosts` after `gitlab-host` | §11.6, §9.9 | — |
| D202 | error texts name key + index + expected form, never the value; public message names the matched `PUBLIC_REGISTRIES` constant | K D125 (owner) | P's echo of `x`/`{r}` (L3) |
| D203 | `ProjectPath` segments `[A-Za-z0-9_.-]+`, not `.`/`..`, no `%`, ≥1 segment; `PathPrefix` per §9.11 + HM regex | P rev 8.3.1 | percent-decoding: bypass |
| D203 amended: Lane A review L4 | `ProjectPath` needs ≥2 segments (namespace + project); `PathPrefix` unchanged (a one-segment prefix such as `acme` stays valid) | GitLab's `/projects/:id` reads a single all-digit segment (`2024`) as a project ID, so a one-segment path would be checked as a path and read as an ID (VD75 "what is checked is what is sent"); every GitLab project has a namespace | refusing only an all-digit single segment: two rules where one suffices |
| D204 | HM: `trusted-registries nullOr (listOf nonEmptyStr)`, bools `nullOr bool`, host `registry` (`REGISTRY_HOST_PATTERN`, D212)/`remote-reads`/`remote-read-paths` per PT-C32, `token-env nullOr` | Rust validates entries | regex for entries in Nix: duplicate rules |
| D205 | locations: image = canonical host (docker.io default) + `api_repo`, `library/` prefixed to a single-segment docker.io repository (`registry-1.docker.io/alpine` = `docker.io/library/alpine`, review L5); chart = host/repo (Registry); component/include = host-or-primary/project (GitLabProject); what = `gitlab-ci:helm-oci`, `helm:values-image` | helm plugins postdate P | — |
| D206 | `remote-read-hosts` origin label `default`/`primary`/`global`/`primary+global` | design example only showed one | — |
| D207 | items 33 (ImagePaths at load) and 34 (`term::is_unsafe` in show) as small tasks | P §17 M-C notes | — |
| D208 | off rows: `Skipped`, reason `pinning off by {rule}`, decided as the first step once the Location is known (images/charts right after parsing; components/includes once parsed into host/project, before `host not enabled`, already-pinned `ok` and `catalog-managed`); references without a Location (`templated`) keep today's rows | P §8.5: every scanned reference with style off is skipped (review L6) | after the existing early rows: an already-pinned ref would print `ok` under off |
| D209 | PD55 warning decided offline per project, once per run | P §11.4 | network check: request for a warning |
| D210 | (revised: T38 M1) M-P's weaker-guard comparison (D177) also judges rules, per cell of the finite selector grid (every compiled `plugin:kind` × `Where::ALL` × own/third-party): per cell the NESTED project's and the start project's effective values come from the run's own fold (defaults, then each layer's base settings and `[[pin.rules]]`, closest layer first, then specificity: `Policy::decide`); a key M-P counts (`GUARD_CHECKS` + `pin.update-major`), or `style = "off"` where the start's style is not off, whose nested value is weaker in a cell warns, naming the nested source that decided that cell (its repository `pin.rules[{i}]`, else its config: D177's `its config` line, which keeps D177's base keys, moved-tags included) and the key, never a value; each (project, source, key) once; this covers start rules narrower than a nested rule and start rules the nested project lacks; the start project's rules never warn and no project's rules are judged against its own base; once per run (T36a, T38) | orchestrator decision (2026-11-20, revising review H2/§M L5; revised after security review M1: T36a's `covers` subset test let narrower or missing start rules pass silently): warning about a project's own rules on every run is noise; the risk is a nested project quietly relaxing what the start project enforces | judging each project's rules against its own base: warns on every run for deliberate local choices; only start rules covering the nested rule (T36a `covers`): bypassed by a stricter narrower start rule (`where = "literal"`, `what = "gitlab-ci"`) or a start rule the nested project lacks (review M1); a `GuardCheck`/`Class::Guard` for `pin.rules`: a rule is not a scalar |
| D211 | host keys: `host_key` = the `HostName` form (lowercase, `:443` dropped) for every comparison (shared SaaS, primary = origin, `bound`, `registry_of`, `RemoteReads`, `gitlab_server`); requests and tokens use the configured address (`Ask.addr`); `[hosts]` keys `h` and `h:443` are a duplicate (exit 2, like D99) | orchestrator decision; review M7: `https://gitlab.com:443` must stay shared SaaS, origin and primary must compare equal | changing the stored `[hosts]` key form: alters credential lookup (CREDS) |
| D212 | `[hosts.h] registry`: new `Kind::RegistryHost` (schema `REGISTRY_HOST_PATTERN`, IPv6-aware, + `x-pin-secret-prefixes`); a value with a `SECRET_PREFIXES` prefix is a config error (exit 2) naming the key, never the value | orchestrator decision; review M8: `glpat-…` is a valid label and `config show` would print it | `Kind::Host`: its pattern rejects `[::1]:5000`, which binary and HM accept (schema drift) |
| D213 | own-path-api requested without the gitlab-ci plugin (toolkit `api_built` false; pin-core without `gitlab`) counts as off: `-v` note `own-path-api: not built without the gitlab-ci plugin`, no warning, no error | orchestrator decision; review M5 | a warning or error: a helm-only build cannot do better |
| D214 | crates/pin-core/Cargo.toml gains `[[test]]` `gitlab_remote_read` and `own_path` with `required-features`; the no-new-dependency invariant names the exception and checks it (CARGOCHECK) | the crate declares every feature-using test target this way (Cargo.toml l.39–87); the `--no-default-features` legs compile every test target (review H4) | `#![cfg]` in the files only: breaks the crate's convention and still needs `test-support` for `pub` access |
| D215 | `config::Verbosity` gains `Quiet`; `Effective.verbose: bool` → `verbosity` + `debug` + `level() -> diag::Level` (debug overrides, PD26) | M-O plan §C (orchestrator where the text names it) | P7-3: extend M4b-3's flag, variable and field. Rejected: a second level type in config: two sources of truth |
| D216 | `pin_core::diag` holds the types and pure renderers; the toolkit owns the run's one `Diagnostics`; every M-O producer is toolkit-side (rows' `Notice`, `TrustLine`, config lines are converted there); `Ctx` gets a handle with the first pin-core producer (V1e-1) | M-O plan §C (orchestrator where the text names it) | pin-core never prints (D197); no unread field now. Rejected: `Diagnostics` in `Ctx` now (P §10.3 "shared through Ctx"): plumbing with no producer (§L O1) |
| D217 | `ReasonClass` (declaration = summary order) + `Skip {class, text}` in `pin_core::report`; `Finding`/`Row.reason_class: Option<_>` set only by `Finding::skipped/unresolved(Skip)`/`unresolve(Skip)`; invariant `status ∈ {skipped, unresolved} ⇔ Some` (debug assertion in `pin_file` + fixture properties) | M-O plan §C (orchestrator where the text names it) | VD56/PD43: class where created, no text table. Rejected: `reason: Option<Skip>`: pinned rows carry classless reasons (moved notes, `--version`) |
| D218 | GitLab lookups keep `Result<_, String>`; `Ctx::lookup_failure(host, text)` = `trust` iff `text` is that host's D45 text (`not_trusted`), else `error`; a `releases: ` prefix keeps the class | M-O plan §C (orchestrator where the text names it) | P §17 "D45 via the list → trust"; ≈ 25 tests compare the `String` errors; one function makes text and class. Rejected: `Skip` through the memo: large churn; class by host alone: a no-client error would read as trust |
| D219 | classes of today's reasons per §D.2; `host not enabled: {h}` = `trust` | M-O plan §C (orchestrator where the text names it) | the host allow-list is a trust gate (the fix is configuring hosts). Rejected: `policy` (§L O2) |
| D220 | `Report.warnings: Option<Vec<Diagnostic>>` after `follow_ups` (before `projects`), set by the toolkit to every settled warning at every level; plugin-crate drivers leave `None`; row key `reason_class` after `reason` | M-O plan §C (orchestrator where the text names it) | P §10.4; `projects_serialised_last` and driver JSON stay. Rejected: always present in pin-core: plugin-crate JSON changes |
| D221 | stderr order: debug, notes (≥ verbose), error lines, then the summary block (on ∧ ≥ default ∧ content) or the warnings (≥ default); `settle` = sort `(file, line, message, severity, class)` (file-less first) + dedup on P §10.3's key `(severity, file, line, message)` (D239); producers pass raw text, `line` escapes (`escape` idempotent) | M-O plan §C (orchestrator where the text names it) | P §10.3; D169 "once" by dedup; one escaping place. Rejected: per-producer escaping: double escapes and misses |
| D222 | header `pin-toolkit: summary: {s} skipped, {u} unresolved, {w} warning(s)` (noun by count); class line `pin-toolkit: summary: {class}: {n} skipped[, {m} unresolved] ({explanation})[: {sites}]` (zero parts omitted), sites `file:line` by (file, numeric line), ≤ 3 + `, … +{n} more` at default; `off` no sites; explanations §F.2 (`error`/`policy` texts per D241) | M-O plan §C (orchestrator where the text names it) | P §10.6 example; builder's call on texts (P §17). Rejected: omitting zero header counts: harder to grep (§L O6) |
| D223 | the summary uses the merged report rows (all projects) and the settled warnings; VD61 hook `Report.orphans` (serde skip, filled by V1d), its note line last; block also when it is the only content | M-O plan §C (orchestrator where the text names it) | P §10.6, VD61 (hook only). Rejected: a separate orphan channel: V1d would add plumbing |
| D224 | quiet via `Report::render_human_rows(keep)`; `render_human()` = all rows | M-O plan §C (orchestrator where the text names it) | PD27; totals keep counting. Rejected: a `quiet` flag inside pin-core's renderer |
| D225 | on a fatal exit the diagnostics so far render before the fatal line at the folded level once `run_mode` recorded it (after `load_run`/`load_sources`), else at `early_level(cli)` (`--debug`/`-q`/`-v`, else default); no summary (amended by D235; plan review L7) | M-O plan §C (orchestrator where the text names it) | the env or global file may be the failing source; one parse of the debug env (D231). Rejected: re-reading env/global for the level |
| D226 | `config show`, `plugins`, `config check`/`schema`: no summary block; their warnings filtered by level (`config show`/`plugins`: the folded level; `config check`/`schema`, which fold nothing: `early_level`) | M-O plan §C (orchestrator where the text names it) | no rows; "end-of-run". Rejected: a block with only warnings in `config show` |
| D227 | S1, S9, S10, S11 get `warning:` class `config` (PD28; P §10.2 table for S9/S11); S10 is decided after the run: only when `report.ran` lacks `{id}` (fixes main spec §14.1 M-P T15) | M-O plan §C (orchestrator where the text names it) | every line one class; the note was untrue in group runs. Rejected: keep S10 a note: hidden at default (§L O3) |
| D228 | classes of existing warnings: S3 foreign-owned config and S14 → `trust`; S12 → `moved`; every other §A.2 warning → `config` | M-O plan §C (orchestrator where the text names it) | P §10.2 (group config ignored = trust; gitignore/trust-gitlab-registry = config). Rejected: `other` for toolkit lines: ungroupable |
| D229 | row 33: `Enum(quiet, default, verbose)`, `G E C`, flags `--verbose`(`-v`)/`--quiet`(`-q`, clap `conflicts_with`), `Show::Value`; a non-bool presence flag's help names the value it sets | M-O plan §C (orchestrator where the text names it) | PD62. Rejected: `--no-verbose` text for `--quiet` (today's `help_line` i > 0) |
| D230 | row `summary`: Bool `true`, `G E C`, `PIN_TOOLKIT_SUMMARY`, `--summary`/`--no-summary`, `Show::Value`, after `verbosity`; `defaults::SUMMARY` drift-tested | M-O plan §C (orchestrator where the text names it) | P §10.1, §7.1, PD64. Rejected: presence-only `--no-summary` (T-D8 superseded) |
| D231 | `PIN_TOOLKIT_DEBUG` parsed once into `Layer.debug`/`Effective.debug` (E, C) | M-O plan §C (orchestrator where the text names it) | P item 32, §14.1 m5 N3. Rejected: carry in `Loaded` only: config mode and run mode would differ |
| D232 | `policy` debug line from `Ctx::decide_at((display, line0), …)` through `Trace::emit` (neutralised), `{file}` = the report's display path (D234), `whose=-` when not computed (D194); `decide` stays for tests | M-O plan §C (orchestrator where the text names it) | file:line known only at the plugin site; one emission point. Rejected: a decision field on `Finding`: more churn |
| D233 | verbose `note: project {display}: group none; repo {file or none}` per collected project | M-O plan §C (orchestrator where the text names it) | P §10.2 (group files arrive with M-G). Rejected: none |
| D234 | the display path reaches the plugin: `Source.display` (`Source::new` = `path.display()`, `Source::shown`), `DynPlugin::plan_shown(.., display, ..)` with `plan` a provided wrapper, `pin_file(p, ctx, path, display, sel, o)` (rows' `file` = display), `pin_inline_image(.., src: &Source, ..)` (plan review H2, orchestrator) | M-O plan §C (orchestrator where the text names it) | P §10.2 `{file}` is the display used everywhere; no home paths in CI logs; `pin_file`'s new parameter makes every caller choose (compiler-checked). Rejected: `decide_at(&Path)` with `Input.path`: absolute; changing `plan`'s signature too: 11 more call sites incl. 3 pin-toolkit tests in Lane A |
| D235 | the tail is rendered once, in `execute_with`, after `run_mode` returns `Ok` or `Err`; `run_mode` records `End { level, summary, report, errors, settled }` when it learns each (plan review H1, L7, orchestrator) | M-O plan §C (orchestrator where the text names it) | early-returning modes (`config check`/`schema`/`show`) keep S1; "each warning once" by construction; fatals after the fold use the folded level. Rejected: a tail at the end of `run_mode`/`config_mode`: misses every early return |
| D236 | walk warnings structured: `WalkWarning { file, line: Option<usize>, message }` → `warn(Config, Some(file), line, message)` (plan review M2, §L O4 flipped, orchestrator) | M-O plan §C (orchestrator where the text names it) | P §10.4 `file`/`line` fields and a prefix-free `message`; fixing it later would change a published JSON contract. Rejected: file-less with the flattened text (the rev-1 recommendation) |
| D237 | record-before-JSON: every push precedes the run's one `settle`, which sits immediately before stdout is rendered; `report.warnings` and the tail come from that one settled vector; `debug_assert!` no push after it; tested both ways (`warnings_match_stderr`, T27) (plan review M3, orchestrator) | M-O plan §C (orchestrator where the text names it) | P §10.4 "same dedup and order as stderr". Rejected: a one-way "each JSON warning on stderr" check: misses stderr-only pushes |
| D238 | `Skipped`/`Unresolved` only through `Finding::skipped/unresolved(Skip)` and run.rs `unresolve`: compiler-enforced where the type checker can see it (`with`/`written` take `Done { Ok, Pinned, Updated }`), a source scan (`skip_sites.rs`, exact hit list) for the direct `status` field writes it cannot see; placeholders stay `Unresolved` (plan review M4, orchestrator) | M-O plan §C (orchestrator where the text names it) | a missed site in a path no corpus exercises would ship rows without `reason_class` in release builds. Rejected: full compile-time enforcement (private `status`, or `Status::Skipped(ReasonClass)`): `Finding`/`Status` are pub-field types in 34 literals and 335 `Status::` uses — far over the task budget; placeholder `Ok`: a forgotten path would read as ok |
| D239 | `settle` dedups on `(severity, file, line, message)` (P §10.3's key) and sorts with `class` as the last tie-break, so the survivor is deterministic (plan review N2) | M-O plan §C (orchestrator where the text names it) | the spec's key; `settle(π(v)) = settle(v)` holds even for one text under two classes. Rejected: dedup on whole-value equality: diverges from P §10.3 |
| D240 | R-SUMMARY sweep as its own REFACTOR task (T26a) whose set comes from a local probe at the block's position; threshold 100 from a grep count of 84 (plan review M1, orchestrator) | M-O plan §C (orchestrator where the text names it) | T26b's RED/GREEN stays precise; the set is measured, not guessed. Rejected: the rev-1 "> 40 → stop" inside T26: would trip; adding `--no-summary` to argv (O9) |
| D241 | explanations: `error` "a lookup or internal step failed", `policy` "the tool's rules leave this reference alone" (plan review L5) | M-O plan §C (orchestrator where the text names it) | `error` also covers `internal: …` rows (I6), `policy` also covers release-age holds (I3); frozen by `explanations_are_fixed` (T3) from Lane 0 on. Rejected: the rev-1 texts "lookup failed" / "the tool leaves this form alone": too narrow |
| D242 | `reason_class` and `warnings[].class` are OPEN sets: later versions may add values; an existing value is never renamed or removed without a report-version bump; a consumer treats an unknown value like `other`. `other` is reserved and not emitted today (notes, the only `other` users, never reach JSON). The `message` texts of `warnings[]` are human-readable, not stable API: consumers match on `class`, `file` and `line` (S5's message comes from the `ignore` crate and changes with its version). Project-scoped warnings carry the project only inside `message` (a `project` key can be added later, additively) | orchestrator (M-O final review L2, N2, N3) | a closed enum would make every later class (V's five, `follow`, M-G) a breaking change under `schema_version` 1; the README promise `one of the ten classes` was the part of the contract that is hardest to change once published. Rejected: closed sets in schema version 1; a stable `code` key now (additive later) |
| D243 | `pin_core::ci::is_ci(vars)`: `CI` set and, trimmed and lowercased, not in {"", 0, false, no, off}; the one CI predicate (M-G reuses it for PD44) | M-R plan §C | PD67: only `CI` is a signal; `CI_SERVER_HOST` rejected by the owner |
| D244 | `REMOTE_READ_SWITCHES: &[RemoteRead { name, prompt }]` in `pin_core::policy::remote_gate`; `widened` takes the list as a parameter; toolkit `SWITCH_FIELDS` (get/off/hosts) and HM `remoteReadSwitches` with drift tests (`switch_fields_match_table`; checks.nix evaluates each schema `reads` value) | M-R plan §C | a new switch is one row per table (P8.1-5); the parameter lets a test-only switch prove it |
| D245 | `gate::apply` runs synchronously in `run_mode` after `gitignore_warnings`, before `projects::prepare`; it rewrites `Loaded.eff` (W off when not applied) | M-R plan §C | the prompt precedes any request (I-PROMPT); every consumer sees the decided value |
| D246 | `trait Terminal` (two `is_terminal`, `read_line`, `write`); `Process.terminal: Option<Arc<dyn Terminal>>`; None = not interactive (not applied, with the warning); only `Process::from_os` sets `Some(StdTerminal)`. Deviation: P §17 said `run_tuned`; the terminal travels on `Process` (plan L14) | M-R plan §C, §L.2 M5 | tests and library callers cannot block on a TTY by default; pin-core's `ResolverEnv` does not learn terminals |
| D247 | `Loaded.repo_named`; only a discovered root file (`RootFile::Read`) is gated; v₋ = fold of the layers without `Origin::Repo` | M-R plan §C | PD12: argv- and env-named files are trusted |
| D248 | H per switch: own-path-api with the switch on → `derive_own_path`: `Known` → not in W, `Ask` → {origin host key}, `Unknown` → ∅; H = ∪; W = ∅ or H = ∅ → no gate; token marker = `auth_for(h) != Anonymous` | M-R plan §C | P8.1-6; reuses M-C's host test exactly |
| D249 | `decide(id, req, inputs, state: impl FnOnce() -> Vec<Remembered>) -> Step`, pure; `state` is called at step 4 outside CI only | M-R plan §C | a run that widens nothing never opens the state file; the CI property is unit-testable |
| D250 | Mode folds CLI > env > global > default; step 2's source = `origin_of(layers, mode set)` ∈ {Env, Cli} (`RunConfig::mode_source`) | M-R plan §C | P8.1-3 |
| D251 | Entry and identity rules: root absolute, lexically normalised, printable (no control or invisible format character; §L O1 deviates from P §13.3, which allowed newlines); origin `""` or `host[:port]/path` with `host[:port]` in `host_key` form and `path` a `ProjectPath` (M-C's charset, L5); reads ⊆ the table; hosts `host_key`; an omitted origin follows D272; a project without identity is never remembered (D274) | M-R plan §C, §L O1, L5 | no secret or terminal control reaches state, export, hint or store; errors name key and index only (K D125) |
| D252 | State read: lstat (regular, no symlink), open, fstat dev/ino equal to lstat's, owner = current user (a root-owned file is refused, O7); ≤ 1 MiB; `version = 1`, `deny_unknown_fields`; entries via `parse_remembered` (D270); TOML errors via `config::toml_error`; any failure → ignored with one `config` warning, not overwritten this run | M-R plan §C, §L O7, L4, L12 | P §9.10 Read and §6.4 `uid == geteuid()`; a root-owned file in the user's state dir signals a `sudo` mistake; no new dependency |
| D253 | Write: parent directory created 0700 (only when the tool creates it), `{file}.tmp-{pid}` `create_new` 0600, write, `sync_all`, rename; the temp is removed on error (not when `create_new` itself failed: not ours); `write_staged` hook for the fault test; no lock; no directory fsync after the rename (plan N3, accepted: a lost entry costs one more prompt) | M-R plan §C | P §9.10 Write; a planted in-place write must fail a test |
| D254 | One module `export.rs` renders the blocks, the Nix module and the hint; sort (root, origin), allow before deny, reads in table order, hosts sorted, empty lists omitted, `date` dropped, stale comment; goldens in `tests/data/` shared by the Rust and Nix checks | M-R plan §C | PD60 one formatter; one golden proves the bytes and the module import |
| D255 | Managed global config = lstat symlink whose canonical path is under `Process.store_dir` (None = `/nix/store`), or an append-open that fails with PermissionDenied/ReadOnlyFilesystem; missing = writable; nothing is written. The append-open may fire inotify on the global config (plan N1, accepted) | M-R plan §C | P "store link or not writable"; `access(2)` needs rustix `fs` |
| D256 | `config show`: `repo-remote-reads.mode/allow/deny` as settings; `# state.remote-reads-file = "…"  # default\|env` (CI: `"none"  # not read in CI`) as a meta comment; the notice right after it; a widened switch's line carries the gate annotation, also without `--origin` (plan O3), its paths through `term::escape`; the `repo-remote-reads.*` lines follow the registry order (after `own-path-api`) | M-R plan §C, §L O3, O4, N4, N5 | P §6.6 rev 8.2; a gated value without its annotation misleads |
| D257 | `pin-toolkit state export [--format toml\|nix] [--all]` and `state prune`: clap subcommands; inputs = the global file only (`--no-config` → none); CI, an ignored state file or a failed write → Fatal (exit 2, stdout empty); unknown `--format` → usage error (D275) | M-R plan §C | PD60; a command may be stricter than a run |
| D258 | Line texts per P's table; `{why}` for `y` and `a` = `answered yes`; `{W}` in table order and `{H}` sorted, joined by `, `; `{global path}` = `global_path(env)` as an absolute path, or `~/.config/pin-toolkit/config.toml` when none (`DEFAULT_GLOBAL_CONFIG`; J1 dev 3) | M-R plan §C | P fixes three `why` values |
| D259 | Identity = (`fs::canonicalize(root)` or the normalised root, `identity_origin(remote)` or `""` for no or a refused origin); entry roots resolved the same way at comparison (D267) | M-R plan §C | a refused origin is the safe side: asked again once readable |
| D260 | Registry rows: `repo-remote-reads.mode` (Enum, "allow", GEC, T, env exception `PIN_TOOLKIT_REPO_REMOTE_READS`, flag exception `--repo-remote-reads`), `.allow`/`.deny` (`Kind::Entries`, Empty, G, T, Never), `state.remote-reads-file` (Path, Doc, NONE, T, Never, Comment); `defaults::REPO_REMOTE_READS` | M-R plan §C | P §17 exception rows (PD64); `PREFIXED_TABLES` would give `…_REPO_REMOTE_READS_MODE` |
| D261 | Reply: trimmed, ASCII case-insensitive; y/yes, n/no; a/always and v/never only under ask-once; empty or EOF → no; anything else repeats ≤ 3 times, then no; a read error = EOF | M-R plan §C | P §9.10 Prompt |
| D262 | `date` = `pin_core::ver::age::iso_date(now_unix())` (UTC) | M-R plan §C | no new dependency |
| D263 | Deferred to M-G: `[repo-remote-reads]` in a group file (the error), PT-C26 trusted-group and loose-in-trusted-folder variants, PD44 (CI reads the global config only when named), the `# ci = true` line, PT-C24's group-file and CI-without-named-global parts, the README sentence on a loose folder below a `trusted-groups` folder | M-R plan §C, §L.2 L13, L14 | no group layer exists yet (D233) |
| D264 | The gate asks for every widened switch with H ≠ ∅, even when no `whose` rule would make the request | M-R plan §C, §L O6 | P §9.10: the gate decides switches, not reads |
| D265 | `config show` and the `state` commands never prompt; `config show` reads the state file only outside CI (annotation and notice), never writes | M-R plan §C | P §6.6 |
| D266 | HM: `remoteReadEntry` submodule (`reads`/`hosts` = `nullOr (nonEmptyListOf …)`, D271), `allow`/`deny` = `nullOr (listOf remoteReadEntry)` (lists concatenate across modules), `prune` recurses into lists; checks.nix compares `remoteReadSwitches` with the schema's `reads` enum by evaluation (plan review N2) | M-R plan §C | P §17 M-R, P8.3-8; a free-form `settings` was superseded (PT-C33) |
| D267 | Entry roots (global lists and state) are resolved at every comparison with a project identity: `gate::resolve_root` = `fs::canonicalize(root)` when Ok, else the lexical root. Sites: `RunGate::new`, `RunGate::remembered`, `gate::not_in_config` (notice, export, prune). Loading stays lexical; output prints the stored root | M-R plan §C, §L.2 H1 | P §9.10 Entries, PD61: a `deny` must hold behind `/home → /usr/home` or `/var → /private/var` |
| D268 | `request`/`apply` take the switch-field slice as a parameter (production: `SWITCH_FIELDS`); M-R proves a loose project's prompt and its `origin = ""` write with a gate-level unit test whose test-only field's `hosts` ignores the origin; the end-to-end loose-project prompt is deferred to V1e-1 (own-path-api has H = ∅ without an origin) | M-R plan §C, §L.2 H2 | an integration test could never pass |
| D269 | Items of `export`, `state` and `gate` without a non-test caller carry an item-level `#[cfg_attr(not(test), allow(dead_code))]`; T32a removed every one (none left) | M-R plan §C, §L.2 M1 | `pub mod` widens the API; a module-level allow hides later dead code |
| D270 | One entry validator in pin-core (`parse_entry`, `parse_remembered`, `EntryErr`) for the global lists and the state file: identity (D251), reads ∈ `REMOTE_READ_SWITCHES` without duplicates, hosts `host_key`-valid, no control or invisible character; global errors map `EntryErr` to key and index texts; a state error makes the file ignored | M-R plan §C, §L.2 M2 | a hand-edited state entry must not carry ESC or an unknown read into export or the HM module |
| D271 | An empty `reads` or `hosts` list is invalid: global config error `….reads: expected a non-empty list; omit the key for every` (exit 2), invalid state entry, HM `nonEmptyListOf`, schema `minItems: 1` (amends P §9.10) | M-R plan §L.2 M3, orchestrator | `[]` would deny nothing, or allow everything on export |
| D272 | `origin` omitted: in a `deny` entry it matches any origin at that root; in an `allow` entry only a project without origin (fail closed both ways). `Entry.origin: Option<String>`; `state export` always prints `origin`, `""` included (amends P §9.10) | M-R plan §L.1 O8 (b), §L.2 M4 | a `deny` must not fail open; an `allow` must not widen beyond what it names |
| D273 | Gate diagnostics are pushed raw to `Diagnostics` (stderr escapes them at render; JSON through serde); only text a writer prints itself (`Terminal::write`: prompt and hint; the `config show` annotation) goes through `term::escape` | M-R plan §L.2 L6 | no double escaping (`\u{1b}` as text inside JSON) |
| D274 | No identity (canonical root not printable, or origin outside the identity form): steps 1, 3 and 4 cannot match, so `decide` gets empty lists and no state; the prompt is shown (escaped); `a`/`v` hold this run with a `config` warning; nothing is written; no hint. In M-R only a non-printable root reaches it; V1e-1 revisits the origin case | M-R plan §L.2 L11 | the safe side is asked again next run |
| D275 | `--repo-remote-reads` is text, checked in `cli::gate_mode()` (the error names the flag and the four words, never the value); `--format` the same: `--format: expected toml or nix` (exit 2) | M-R plan §L.3 L1 (T28a) | K D125 echo rule: clap prints the value and its control characters raw |
| D276 | State read: a file with a group- or other-write bit (`mode & 0o022`) is ignored like a foreign-owned one (`writable by group or others`); a directory with one makes every read ignored, the missing file included (`in a directory writable by group or others`); one `config` warning names the file; answers hold for the run only; Unix only | M-R plan §L.3 L2 (T28a) | another local user could add `always` entries to a 0666 file and widen reads under ask-once; like ssh StrictModes |
| D277 | The CI guard of the state file sits in `RunGate::load`, the only reader in the gate; `remembered`, `preview` (T29) and the notice (T30) reuse `load` | M-R plan §L.3 L3 (T28a) | one choke point, testable (P12b); a guard per caller could be bypassed by a new caller |
| D278 | `write_staged`'s `create_new` has a test (`write_refuses_existing_temp`); the dev/ino check, the post-read cap and the fstat owner check are untested: accepted residual (a race or a foreign uid only) | M-R plan §L.3 L4 | a test seam for the races costs more than the same-user residual it would prove (R5) |
| D279 | Security checkpoint N1–N6 deferred (§14.1); N6's carry-overs bind T29–T32 and are checked by T36 | M-R plan §L.3 | none is reachable as a fail-open in M-R |
| D280 | The V1a baseline is BASE = M-R.T37. T1 records `drift.rs` (17 insta snapshots: 4 modes × 2 formats × 2 verbosities + sorted debug policy lines) over a composite corpus before any production change. SNAP0 compares against B1 = the T1 commit; DRIFT0 freezes drift.rs at B2 = the T2 commit. A needed fix is re-recorded at BASE code and committed as `V1a.T1: re-record …`, which moves B1 and B2 (Invariants, Re-baselining; plan review L-b, L-c, orchestrator). | V1a plan §C (orchestrator) | Insta snapshots are the repo's established frozen-output mechanism. Recording at BASE makes "byte-identical to the commit V1a starts from" literal. B1 closes the gap where SNAP0 against B would miss edits to the new snapshots. Rejected: Building a BASE binary at test time and diffing live (two builds, slow, not Nix-friendly); relying only on the existing per-fixture snapshots (single plugin, single file: they cannot see cross-file write and error timing, multi-project runs or exit-code aggregation; plan review H1, orchestrator) |
| D281 | `yaml::tree` is `src/yaml/tree.rs`, a child module of `yaml`. It runs `parse` once (scan's own retries) for the final source, then a second parser pass that feeds every event to an embedded scan `Walker` first and attaches the walker's own `ScalarRef`/`Alias` output. Its own bookkeeping covers only keys, collections and the subtrees scan hides. scan's code is untouched (SCAN0). | V1a plan §C | Value scalars equal scan's by construction (§5.8 "spans equal scan's"); discovery parity cannot regress. Rejected: A generic event-sink refactor of `walk` (touches scan: parity risk for no gain); an independent tree walker (duplicated span logic would drift); building the tree from scan's `Node` list (keys, anchors and tagged subtrees are not in it) |
| D282 | Tree shape: `Doc { index, root: Option<Tree> }`; `Tree::{Scalar(ScalarRef), Map { id, anchor, entries }, Seq { id, anchor, items }, Alias { id, span }, Tagged { tag, args: Vec<Word> }}`; `Entry { key: Key, value }`; `Key { text: Option<String> (None = complex), span }`; `Word { value, span, style }`. Merge keys stay entries with key `<<` (`Entry::is_merge`). `!reference` args are the depth-1 scalars of the tagged node. `id` is scan's collection id. `tree(text)` takes no `ScanOpts` and does not mask templates. | V1a plan §C | §5.8 fixes only capabilities; the consumer resolves merges. Equal ids let V1b join a `ScalarRef.parent` to its map. The consumers V names are gitlab-ci pipeline files, which are never masked. Rejected: Resolving merges inside `tree` (§5.8 says the consumer does); a `tree(text, opts)` with masking (no consumer; a second error surface) |
| D283 | `pin_core::origin` is pure and ungated, with §5.2 types field for field, `pub use crate::report::{ReasonClass, Skip}`, and `Composed::{text, defs, tail, splice, class}`. A private `placed()` lays out leaves with text offsets, `via` and the enclosing `Var` range. Splice refusal reasons are `pub const`s (`OUTSIDE`, `CROSSES`, `COMPUTED`, `NOT_VERBATIM`); a reversed range and any range of a value without a non-empty leaf are `OUTSIDE` (plan review L-f, orchestrator). `class()` follows VD33: the innermost `via` def's `Var` range covers all of `text()` ⇒ `Variable`. It is the class of one use; §5.4 step 3 gives the class per group, so V1d derives a group's class from its uses' `class()` and decides any disagreement between them (plan review L-h, orchestrator). No `Site` builder from a `ScalarRef` in V1a. | V1a plan §C (orchestrator) | §15 leaves the module layout to the builder. Keeping `Skip` in report preserves D217 and M-O's call sites. A `Site` builder needs the verbatim rule's reader (V1b/V1d) and would be dead code now. Rejected: Moving `Skip` into origin (churn across plugins); computing `Class` in V1d's grouping only (§10 lists class in the origin unit layer) |
| D284 | `run_project(routes, ctx, o) -> Report` keeps `run`'s signature and is called once per project by `run_mode`. The P §5.9 loop, `set_project`, trust lines and the per-project summary stay in the toolkit. §5.4's `envs` and `files` parameters arrive with their first reader (V1b/V1d). | V1a plan §C | It is the smallest change that gives "per project then plugin". The project-level plumbing already works per call. Rejected: One call for the whole run (moves trust-line and summary plumbing into pin-core for no V1a need) |
| D285 | `run_project` algorithm: (1) read every routed file once into a `RunFile { text }` table before any pass (VD43); the table index is the `FileId`, and `file_of` maps each route to its entry (one entry per physical file, D291; no `RunFile.id` field, plan review N, orchestrator); (2) one pass per plugin id in first-route order; a pass first plans every one of its files (`plan_file`: today's `plan_shown` + finish checks), then writes each file once (`finish_file`); (3) rows and errors go into per-route slots and are merged in route order. The per-file row order is unchanged: a stable sort by line, with no new column sort. | V1a plan §C (orchestrator) | §5.4 steps 1, 2, 5, 8, 9 with zero drift: route-order merging makes `run_project`'s `Report` equal `run`'s (P-order, P-VG4); the toolkit re-sorts rows by display path in `Report::absorb` anyway (§D.2). A column sort could reorder rows a plugin emits today (drift). §5.4 step 9's (line, column) order already holds through the `Plugin::scan` contract (targets sorted by (line, start), plugin.rs l.334) and the stable line sort; V1d's group rows must merge into that order (plan review N, orchestrator). Rejected: Interleaved per-file processing (no pass structure for V1d to extend); sorting rows by (file, line, column) (drift) |
| D286 | VD15 (the concurrency bound per pass rather than per file) is deferred to V1d (main). In V1a, files of a pass are planned sequentially and `--concurrency` bounds the resolutions of one file, as today. | V1a plan §C | It changes request interleaving and the debug order and gives no V1a benefit; V1d's grouping is where it matters. Rejected: A pass-wide semaphore now |
| D287 | The legacy `run` stays as `#[doc(hidden)] #[cfg(any(test, feature = "test-support"))]`, the differential oracle of `run_project`, through V1d. The V1d close-out deletes it and run_routes.rs (main Q2). BUILDS proves no normal build reaches it. | V1a plan §C | The oracle is what proves VG4 over real corpora (T19, T20). Rejected: Deleting it now (loses the oracle while V1b–V1d reshape the pass); keeping it public in the normal build (a second driver could be called by mistake) |
| D288 | `--no-variables` (PT-C14) moves from V1a to V1d. The §14.1 M-C L1 pointer is updated (main Q1). | V1a plan §C | V1a has no variable resolution to switch off; V1d makes variables user-visible. Rejected: Building the flag in V1a as a no-op (a dead switch) |
| D289 | `--debug` trace lines follow the plugin passes, so with interleaved plugins their order may differ from BASE. The harness compares the policy debug lines as a sorted multiset at `--concurrency 1`. stdout, exit codes, bytes and default/`-v` stderr stay byte-identical. | V1a plan §C | The trace is diagnostic, not output (VG4 names rows, edits, exit codes); the multiset proves the same decisions are made. Rejected: Forcing route-order resolution (defeats the pass structure V1d needs); not checking the trace at all |
| D290 | `pin_file` = `read_text` → `plan_file` → `finish_file`. `run_project` uses the same three functions; `DynPlugin` is unchanged in V1a. `finish_file` also returns the bytes it wrote (`None`: nothing written), which `run_project`'s table keeps (D291). | V1a plan §C | One implementation of the per-file finish (`mark_invalid`, `mark_overlaps`, `ordered_splices`, the write rules), so the two drivers cannot drift. Rejected: A copy of the per-file code inside `run_project`; new object-safe `DynPlugin` pass methods now (V1d decides them with `project`/`resolve_use`) |
| D291 | (plan review M1, orchestrator) One physical file under two names is one table entry. On Unix, `run_project` identifies a route's file by `fs::metadata` (follows symlinks) `(dev, ino)`; routes with one identity share one `FileId` and one read. A route whose metadata fails, and every route off Unix, gets its own entry. A pass runs in rounds: round k holds the k-th route of each file in the pass, in route order; a round plans its routes, then finishes them. After `finish_file` wrote, the entry holds the written bytes, so a later round or a later pass plans on them; dry-run, check, a write error or no splice leave it unchanged, as they leave BASE's disk. Same-plugin aliases therefore get BASE's rows in every mode: the second name sees the first name's pins and reports `ok`, and writes nothing. | V1a plan §C (orchestrator) | BASE runs read → plan → write per route, so a second name reads what the first wrote. A read-all-first table without identity would report the second name `pinned` (stdout, JSON and summary drift) and, across plugins, let a later pass write the original text plus its own edits over an earlier pass's pins (a lost update the run causes itself). `(dev, ino)` catches symlinks and hard links with one `stat` per route and no new dependency. Rejected: Accepting it as a residual (the reviewer's option (a); main: a lost update in written bytes is not acceptable); `fs::canonicalize` as the key (misses hard links); deduplicating in the walk (drops the second name's rows: user-visible drift); re-reading each file from disk per pass (breaks VD43's one read) |
| D292 | (plan review M1, orchestrator) Rows of an alias across plugins: each route's rows are its plugin's plan over the file's bytes at the start of its round, i.e. the bytes read plus every write of an earlier round or pass. Both plugins' edits land. When the pass order equals the route order, the rows are BASE's. When it differs (`[fa:w, fb:x, fa:link-to-x]`: fa plans link before fb plans x), the rows are BASE's whenever neither plugin's edits change the other's targets, which holds for plugins with different kinds of target (T16a, T19); otherwise a plugin may see the other's edits in the other order. | V1a plan §C (orchestrator) | The pass structure (D285) fixes the plan order per plugin; matching BASE in every contrived case would need per-file interleaving across passes, the structure V1a replaces. Two plugins claiming one physical file needs explicit arguments naming both names. Rejected: Splitting a pass whenever a later route of another plugin shares a file (pass order would depend on aliases; V1d's grouping needs whole passes); refusing aliased routes with an error (new behaviour, exit-code drift) |
| D293 | (plan review L-i, §L L5, orchestrator) S15 ("a second run edits nothing") is checked as: run 2 changes no byte and pins or updates nothing, and each of its rows is `ok` or `skipped`, or `unresolved` with the same `(file, line, reference)` unresolved in run 1. | V1a plan §C (orchestrator) | S15's intent is "0 edits"; run 1 decides what can be resolved, and a reference the fakes cannot resolve stays unresolved without any edit either way. Rejected: Requiring every row `ok`/`skipped` (the corpus would have to avoid every unresolvable reference, which hides real fixtures); checking bytes only (misses a run that would pin again) |
| D282 amended: T22 final review L3 | `Tree::Tagged { tag, args, span, anchor }` (`span`: from the node's first property to its end; `anchor`: the node's own anchor, which a tagged collection or scalar used to lose). `Tree::Alias { anchor, span }` replaces `Alias { id }`: the anchor id is the parser's, while `Map`/`Seq` `id` and `ScalarRef::parent` stay node ids. `Tree::anchor()` and `Doc::anchored(anchor)` resolve `*a` to the node that carries it (pre-order, aliases not followed). Otherwise D282 as written | before V1b's first reader: a dropped anchor left `*a` dangling, and one name for two id spaces invites comparing them | documenting the two id spaces only (a span-less tag and a dangling `*a` would stay) |
| D283 amended: T22 final review L4 | `Composed::splice` also refuses (`NOT_VERBATIM`) a range whose bytes would reach past the verbatim bytes of its leaf; an inconsistent leaf cannot splice into the next token. Otherwise D283 as written | the invariant lives in a reader's `Part::Literal`, which V1b builds; one comparison guards it | a `Part::literal` constructor only (the pub fields would stay open) |
| D285 amended: T17 review N1 | errors come back in route order *within their plugin*: `Report` keys errors per plugin, so the order across plugins is not observable (`project_errors_in_route_order` pins the per-plugin order). Otherwise D285 as written | the wording matches what the tests can see | — |
| D291 amended: T22 final review L1, L2 | identity = the canonical path (`fs::canonicalize`, symlinks resolved; the path as given when that fails) and, on Unix, `(dev, ino)` with `nlink`. Two routes are one entry when their canonical paths are equal, or when they are hard links (equal `(dev, ino)`, both `nlink > 1`). Equal `(dev, ino)` with `nlink == 1` on either side is two files (inode reuse on an exotic filesystem). Off Unix the canonical path alone, so a path routed twice is one entry on every platform (oracle: the path-only driver, `same-path-twice`). Otherwise D291 as written | off Unix a path routed twice lost pins (L1); equal inode numbers without a link are not one file (L2): the worst case was another file's bytes written to the second path. Only hard links need `(dev, ino)` (Windows is not built) | `fs::canonicalize` alone (misses hard links); `(dev, ino)` alone (merges reused inodes) |
| D294 | **V1b/V1c boundary (`vars` core).** V1b builds: (1) §6.3 step 2 (top-level `variables:` after the include merge; `inherit:variables` false or list) and step 3 (job `variables:` after `extends` and `!reference`, job wins by key; `variables: null` drops; `variables: {}` → the VD27 scope skip); (2) a binding reader `read_binding` that turns a non-null scalar into a `Definition` and anything else into `Unreadable($X has no string value)`; (3) the lexer: `$NAME` and `${NAME}` in every sink, `%NAME%` in definition values, NAME = `[A-Za-z0-9_]+`, every other `$` form one `Unsupported` token reported as `unsupported expansion <tok>`; (4) `compose`: recursive `Part::Var`, cycles, a name missing from the scope looked up in `Computed`, then the undefined texts of rows 15 and 47; (5) include-path expansion against `Computed` only (§6.6 texts). **V1c only adds:** entries in `Computed` and its fallback for run-time `CI_*`/`GITLAB_*` names (§6.5, VD60, VD72), built from `ProjectEnv`; `Unreadable` bindings for §6.3 steps 4–5 (rules:variables, matrix); `read_binding` arms for the hash form (`value:`, `expand: false`, `options:`), typed plain scalars (VD28) and block or multi-line values (frozen); `Unsupported` texts of rows 31–32 (row 30's text is already the generic one); include-entry uses (rows 37–39) and image-paths uses (row 48) as new `Target` variants and `Inputs` fields. Signatures that V1c keeps: `Computed::get(&self, name) -> Option<Result<String, Skip>>` (owned, M1; V1c adds a `run_time` switch), `Inputs` (a struct with `Default`), `Target` (an enum), `read_binding(…, ctx: &ScopeCtx)`, `compose(…, env: &Env)`, `Env::new`. Named hooks, none built here: (a) `unsupported_text(tok) -> Skip` (rows 30–32); (b) a `Binding::Raw(DefId)` arm, or a flag on `Def`, that `compose` honours without lexing (row 22, `expand: false`); (c) `ScopeCtx { frozen, display }` (rows 25, 42); (d) `Env::new(&Computed)` with the fields V1c extends (the include sink for rows 37–38: `percent` and the §6.6 texts); (e) the row-13 tail check runs after `finish`, in `evaluate` | V1b plan §C | rows 1, 3, 11, 12, 20, 26 and 27 are V1b's (V §15.1 row 8) and need compositions. Extension points with the final shapes mean V1c adds arms and fields and rewrites nothing (main A1) Rejected: Building all of §6.3–§6.6 now (pulls V1c's rows and `ProjectEnv` into V1b); stubbing compositions (rows 1–12 could not be tested) |
| D295 | **Nothing is wired.** No `Plugin::project`, no `ProjectEnv`, no FS-backed `ProjectFiles`. `run_project`, the toolkit and helm are untouched (WIRE0). V1b is not user-visible: zero drift, DRIFT and SNAP0 stay gates, no README task | V1b plan §C | D290 leaves the pass hooks and `DynPlugin` to V1d. The model has no consumer before V1d's grouping and rows (main A2) Rejected: Calling `evaluate` from `run_project` and discarding the result (cost and risk for no output) |
| D296 | `pin_core::files`: `ProjectFile { id, rel, display, in_run, text }` (§5.3 without `external`) and `ProjectFiles { run_files, get, glob }`, re-exported from `plugin`. `include_glob(pattern) -> Regex` implements GitLab's conversion ([G2]) once for every implementation (amended T27 M1: `-> Option<Regex>`; a pattern the regex crate refuses, such as one past its size limit, is `None` and matches nothing, so the include is `no file matches`). `MemFiles` (test-support) is the in-memory implementation, with ignored and unreadable files. V1e-1 adds `external` (a field and a trait method with a default); V1d builds the FS implementation (§L L1) | V1b plan §C | the model needs on-demand reads and globs, and the trait is §5.3's. One glob function keeps the test double and the future FS implementation equal Rejected: Defining the trait in pin-gitlab-ci (§5.3 puts it in pin-core, and helm will need it); globset (other `*` semantics, and a new dependency for pin-core) |
| D297 | `Site::new(file, text, line, span, value, comment_ok)` in origin: `verbatim` = the inner range (without quotes) when the token is one line, non-empty and `text[inner] == value`. `comment_ok` = discover's line rule (discover.rs l.274), computed from the tree's scalar and alias spans | V1b plan §C | §5.2's definition of `verbatim`, applied once in a pure place. The same comment rule as today's per-file targets Rejected: A constructor taking `&ScalarRef` (would make the ungated origin depend on `yaml`) |
| D298 | Merged-tree representation (V §15 leaves it to the builder): `Value::{Scalar(Rc<Scalar>), Map(Rc<Map>), Seq(Rc<Vec<Value>>), Reference(Rc<Vec<String>>), Broken(Rc<Skip>), Opaque}`. `Scalar { site, value, style, null, top, doc }`. `Map` is ordered, with unique keys (first position, last value). Aliases share `Rc`s, so every scalar keeps its `Site` | V1b plan §C | V §6.1's requirement that the merged tree keep every scalar's `Site`. `Rc` sharing keeps aliases linear (§K R4). `Broken` carries a `!reference` failure to exactly the uses that read it Rejected: Re-using `yaml::Tree` with an overlay (merge and extends need owned, re-combinable values); `IndexMap` (a new dependency) |
| D299 | YAML merge keys and duplicate keys follow Psych ([G6]): `<<` with a map or alias overwrites earlier keys and is overwritten by later ones (positional); `<<` with a sequence lets earlier items win; any other `<<` value is a literal key; a duplicate key keeps its first position and takes the last value | V1b plan §C | GitLab loads CI YAML with Psych, so GitLab's semantics are Psych's, not the YAML spec's "explicit keys win" Rejected: The YAML 1.1 merge-key spec (differs from what GitLab does) |
| D300 | **Includes** ([G1], [G2]): the forms of §F.4. Nested includes are merged first and later includes win; the root is merged last; maps deep-merge and the rest is replaced. Every occurrence of a twice-included file is merged (the last wins). A file already on the DFS stack is `include cycle`, because GitLab rejects loops ([G1]). More than 150 include occurrences is `more than 150 includes`. A local path is stripped of one leading `/`, `.` and empty segments are dropped, and `..` is `outside the repository`. A glob's matches drop the including local file (M3, [G8]). `.` and empty segments are followed (N5: lenient; GitLab looks them up verbatim and fails, so the pipeline is rejected either way). A glob uses `include_glob`, results sorted, and no match is `no file matches`. A load failure gives `not found`, the read message or the parse message. An empty config is `empty file`, a non-map config is `not a mapping`, and an unknown entry is `not a valid include entry`. All of these render as `include <label> cannot be followed (<msg>)` with class `follow`; `<label>` is the path as written (a glob's matched rel) | V1b plan §C | V §6.1's merge order and unreadable-include rule (VD5), with GitLab's documented behaviour for duplicates and loops. The budget bounds diamond-shaped include graphs Rejected: Deduplicating includes (same values but different positions); following a cycle once (GitLab rejects the pipeline) |
| D301 | External includes (`project`, `component`, `remote`, `template`, a URL string) make the pipeline incomplete with `include <label> is not followed in this version` (class `follow`; VD42 labels). V1e-1 replaces this for `project` and `component` with following | V1b plan §C | an unseen file may define or read any name (VD5). The skip is the safe outcome until V1e-1 (main A3) Rejected: Ignoring them until V1e-1 (unsafe compositions in the model V1d will consume) |
| D302 | A file reached through a conditional entry (`rules:`) is conditional, and so is everything it includes, transitively. A file that is conditional in any pipeline freezes its definitions: `$X is defined in a conditionally included file (<f>)` (class `frozen`) | V1b plan §C | VD6: presence depends on run-time rules, and a nested include is present only if its includer is Rejected: Freezing only direct entries (a nested definition would look certain) |
| D303 | **Roots** (V §6.1, VD3, VD4). G = include edges from walked ∪ `.gitlab-ci.yml` ∪ files reached from them. Primary roots, in order: `.gitlab-ci.yml` (Main, also when not walked); walked files with in-degree 0, sorted (Orphan); then, repeatedly, the lowest unreached walked file (Cycle). Trigger children (`trigger: include:` local targets of the extended jobs) are queued as Child and processed before the next primary root; each rel is evaluated once and the first kind wins (L9: the kind is fixed by the pre-pass in T24, before the Orphan pass). Amended T27 (final review L1): a triggered primary root that no evaluated pipeline reaches (it triggers itself, or a trigger cycle among such roots) is evaluated after the other roots, as a Child (`trigger_cycle_still_evaluated`) | V1b plan §C | the spec's definition, made deterministic. Children first, so a walked child pipeline is a Child, not an Orphan Rejected: Children as separate graph nodes (the spec keeps `trigger` edges out of G) |
| D304 | **`extends`** ([G3], [G4]): after the include merge; bases deep-merged in order, then the job. The checks, in [G4]'s order: `extends: <b> is not defined`, `extends: <b> is not a mapping`, `extends: nesting too deep (more than 11 levels)` (an entry with its own `extends` and more than 10 ancestors, so at most 11 hops), `extends: circular dependency (<k> -> … -> <k>)`. The error skips every use of the pipeline with that text (class `policy`; D315, owner-approved 2026-11-26; the first draft skipped per job) | V1b plan §C | GitLab's own algorithm and limits, scoped per job as V §6.2 says (§L L2) Rejected: GitLab's whole-pipeline rejection (V §6.2 scopes it per job) |
| D305 | **`!reference`** ([G3], [G5]): after `extends`, `dig` on the extended config, resolved recursively. `!reference: <p> not found` (a miss, a non-map step, a null or `false` value), `… is not valid`, `… is part of a circular chain`, `… nests more than 10 levels` (V §6.2's bound; GitLab's resolver has no nesting limit: the docs' ten levels are for `script` arrays, [G5]). The failure becomes `Value::Broken` in place, and since D315 the first failure gates every use of the pipeline. Validity is the T8 form check (flow or block sequence); the item types are not checked (L4 residual, §J). The walk is memoised by `Rc` pointer (class `policy`; `<p>` printed `[.a, b, C]`) | V1b plan §C | GitLab's resolver order and miss rules; V §6.2's "for uses that need it" Rejected: Resolving before `extends` (GitLab resolves after) |
| D306 | **`default:`** ([G7]): after `extends` and `!reference`, a job without `image`/`services` takes `default.<key>`, else the deprecated top-level `<key>`, unless `inherit:default` is `false` or a list without the key. `default:` wins per key when both exist (§L L10); GitLab rejects such a config (`InheritError`, `default.rb` `overwrite_entry`: "<key> is defined in top-level and `default:` entry"), so the choice is harmless. Trigger jobs take no default (M5: GitLab's `bridge.rb` has no `image`/`services` entry). A null `image:` counts as unspecified (L3). `inherit(job, key)` is shared with `inherit:variables` | V1b plan §C | V §6.2. GitLab applies defaults when composing job entries, after the config is expanded Rejected: Applying defaults before `extends` (a key from a base must win over the default) |
| D307 | **Uses and reasons.** Job uses come from `image`, `image.name`, `services[i]` and `services[i].name` whose value contains `$` (literal-only references stay per-file, VD14). Each use is composed in its job's scope. `finish` then applies the gates in order: pipeline incomplete (D300/D301), the pipeline's first `extends` or `!reference` error (D315, whole pipeline), the scope failure (VD27, a broken `variables`). A gated use keeps the definitions its composition read (VD37). Classes: `follow` (includes), `policy` (`extends`, `!reference`, unsupported expansion, unread document, variable cycle; N6), `unknown-value` (undefined, `variables: {}`, no string value, `Computed` errors, the expansion budget of D316), `frozen` (conditional) | V1b plan §C | VD56 wants classes set at creation from P §10.6's closed set; the precedence reports the broadest cause first Rejected: Classing `extends`/`!reference` as `error` (P §10.6 reserves it for failed lookups and internal steps) |
| D308 | **Own scope (VD12).** Each per-file target shape (discover's `image_kind`: `image`/`services` at the root or one key down) with `$` that no job use of the pipeline covers becomes one use. In the config document, its scope is that of its top-level key when that key is a job-like key of the extended config (else the global bindings), and its context is the written scope. In any other document, it is `document <n> of <f> is not read by GitLab` (policy) | V1b plan §C | VD12 for library templates and shadowed sites. Matching discover's shapes gives V1d's claim invariant by construction (P-claim). L7: a walked file that no evaluated pipeline merges (budget cut-off) has no uses, so V1d must not assume claim coverage there (D.3) Rejected: No use for unread documents (would break V1d's "every `$` target is claimed" invariant) |
| D309 | Context and scope strings from the top-level key: `job <k>`; `hidden job <k>` (`.k`); `top-level` (`variables`, `image`, `services`, root-level scalars); `default`; `key <k>` (other keywords). Job uses: `job <name>`. One `DefId` per (file, `span.start`, name); `Project.defs` is in id order. `occurrences` and `claimed` stay empty (V1d) | V1b plan §C | V §5.2's examples ("job build", "top-level", "hidden job .tpl"); a stable identity across jobs and pipelines Rejected: Per-job definitions (one site would get many ids) |
| D310 | **Test layer:** the pipeline unit uses inline `MemFiles` cases in `tests/pipeline.rs`, rendered to lines (§F.10), with exact expected vectors. It deviates from V §10's `tests/fixtures/vars/<case>/` wording (main A6) | V1b plan §C | each case is a few lines of YAML; input and expectation side by side; no insta, so SNAP0 stays clean and nothing is accepted blindly Rejected: Fixture directories (inputs far from their expectations); insta snapshots (blind acceptance) |
| D311 | **Compact drift harness (T1):** per-file Myers line diffs with an apply self-check; check asserted byte-equal to dry-run (4 snapshots dropped); `-v` stored as a diff over v0 with an apply self-check. 17 files → 13, ≈ 50 k → ≈ 12 k lines. Recorded at BASE in a temporary worktree (§B.4) | V1b plan §C | V1a follow-up L5. Zero coverage loss is proven in the test itself (main A4) Rejected: sha256 plus changed lines (a hash hides what changed); a diff crate (CARGO0) |
| D312 | N2: `pin_core::test_support::tree_matches_scan(dir, min_files, min_ok)` (test-support and yaml); both `tree_parity.rs` files call it with their constants | V1b plan §C | one implementation of the parity check (V1a N2) Rejected: Leaving both copies (they drift) |
| D313 | **Texts.** An undefined name gives row 15's text, except in an Orphan root's pipeline, which gives row 47's (with the root's display). V1c splits off the computed and run-time names. For an include path with `$X` that `Computed` cannot answer, the §6.6 text is chosen after the merge: `X` is a key of the merged top-level `variables:` → `(CI-file variables do not apply here; GitLab reads it as empty)`, else `(a settings or trigger variable)` | V1b plan §C | V §6.8's fixed texts (§15: verbatim). §6.6 distinguishes the two cases, and only the merged view knows whether `X` is a CI-file variable Rejected: Choosing before the merge (an include could define `X` later in merge order) |
| D314 | A build-up allowance: `#![cfg_attr(not(test), allow(dead_code))]` in pipeline/mod.rs and vars.rs from T2 to T25, removed in T25 (grep-checked) | V1b plan §C | the lane pieces are `pub(crate)` and unused until `evaluate` calls them, and clippy runs with `-D warnings` Rejected: Making the internals `pub` (an accidental public API) |
| D315 | **Whole-pipeline gate for `extends` and `!reference` errors** (owner-approved 2026-11-26; orchestrator's proposal, L2). Any `extends` error (unknown base, not a mapping, nesting, circular) or `!reference` error anywhere in the merged configuration, in any top-level entry (hidden or unused included), gives every variable use of the pipeline the first such error: the first `extends` error in top-level key order, else the first `!reference` error in top-level key order (any `extends` error beats any `!reference` error; checkpoint L3). Class `policy`. It is a gate like VD5's for includes, applied after the include gate and before the scope failures (D307). Amends V §6.2 (done in the T0 fix commit) and D304, D305, D307; supersedes the per-job rule of the first draft | owner (2026-11-26); orchestrator | (a) GitLab rejects the whole pipeline for any such error, even in an unused hidden template (`Extendable` walks every key; `RESCUE_ERRORS` ⊇ `ExtensionError`, `TagError`, [G3]); (b) a job whose configuration cannot be built hides what it would read: a typo base (`extends: .bse`) next to `image: $IMG-alpine` would let V1d pin the base's `IMG` for another job, which the user's fix then contradicts (VD5's "an unseen file may read any name", applied to an unseen base); (c) it is simpler: no per-job error map decides which uses fail (M2's memo fix still makes the error set independent of key order); (d) the cost is nil: such a pipeline does not run, so the user must fix it before any pin matters Rejected: Per-job skipping (V §6.2's first draft): reads of an unseen base can be wrong |
| D316 | **Expansion budget (M6).** `compose`'s `expand` counts every part it builds (`Var` included) and the text bytes it produces; past 10 000 parts or 64 KiB of text the composition fails with `variable expansion too large` (class `unknown-value`) and stops recursing. The reason is a hostile-input cap: a 42-line file with doubling definitions makes 2^40 leaves, so one use could hang or exhaust memory. GitLab bounds only the bytes (`Collection.check_expanded_size!`, `MAX_EXPANDED_SIZE` 10 MB, which falls back to the unexpanded value; [G9]); pin also counts parts of every kind, `Var` included (about three times the leaves), which is stricter (final review N). Both numbers are far above any honest image reference | V1b plan §C | Hostile-input bound (the blow-up of §K R4). An unbounded expansion; an error without a reason class |
| D317 | **Header and config document (L1), as GitLab reads them.** Document 0 is a header when it is a map with the key `spec` (other keys may sit beside it) and the file has at least two non-empty documents (`multi_doc_yaml.rb` splits into at most three pieces; `result.rb` `has_header?`). Then GitLab's config is the last piece (`content`), which the plan returns as `docs.len() - 1`. A single spec-only document is no header, it is the config. Without a header the config is document 0, as before; a non-header file with several documents is not re-verified here (§J residual). Amends V §6.1 (done at T28) | V1b plan §C | L1: the T0 reviewer read GitLab's `result.rb` and `multi_doc_yaml.rb`; the fixture `ci-multidoc.yml` is a header with two more documents, whose config is the third piece Rejected: V §6.1's "document 1 is the config": a single spec-only document would index a missing document, and a header with siblings or a third piece reads differently in GitLab |
| D318 | **`!reference` resolution budget** (T27; orchestrator-approved 2026-11-26). `resolve_refs` counts its resolution steps per pipeline: every reference it resolves and every map or sequence it visits below a reference (the chain is not empty), memo hits included. The top-level walk is not counted: the memos keep it linear in the file size, so a large honest configuration cannot reach the cap without references. Past 100 000 steps every further step returns a `Broken` `!reference resolution too large` (class `policy`) at once, without walking, so the work after the cap stays bounded whatever follows it. That failure is a `!reference` error like any other: D315 skips the whole pipeline with the first error in GitLab's order, which in practice is the genuine one (an explosion needs failing subtrees, and the first of them is walked, failure included, before it repeats), so the overflow text sits in the tree but is in practice not the reported reason; it is reported only when the cap is hit before any failure (a reference target of more than 100 000 nodes). The reason is a hostile-input cap like D316: references that fan out over distinct paths (b per node over 10 levels) make b^10 chains, all failing, and a failure is memoised only per (node, chain); b = 4 (200 lines) took 7 s in a debug build, and 6^10 in 420 lines extrapolates to hours. 200 jobs with 3 references each take 1 000 steps (`reference_steps_realistic`). Tests: `reference_fan_out_is_bounded` (the overflow in the tree, the genuine first error reported, a test-only step budget), `hostile_reference_fan_out_is_bounded` (through `evaluate`) | orchestrator (2026-11-26) | A hostile-input bound (§K R4) that keeps D305's texts and D315's order Rejected: A coarser memo key: the result depends on the chain through the circular check and the depth, so a sound key must keep the chain paths the subtree can reach, which is costly and has no clear bound. The overflow taking precedence over earlier errors: it hides the genuine error the user must fix. Counting the top-level walk: a large honest configuration could reach the cap |
| D296 amended: T27 M1 | `include_glob(pattern) -> Option<Regex>`: a pattern the regex crate refuses (past its size limit; 20 000 `*` panicked in `Regex::new`) is `None` and matches nothing, so the include is `no file matches` (class `follow`, pipeline incomplete). `ProjectFiles::glob` says the same for every implementation (trait doc; test `huge_glob_matches_nothing`). Otherwise D296 as written | a panic on hostile input, in a function V1d's FS implementation also uses | — |
| D300 amended: T21 review M1, M2 | A glob drops its includer, and the main `.gitlab-ci.yml` is a Local parent as well: GitLab loads it through an internal include (`project_config/project_setting.rb`, `source.rb`), and `location_expander.rb` skips the parent's own location, so the main file's own glob match is dropped too (`root_glob_skips_gitlab_ci_yml`). `include: null` and null items are dropped (`mapper.rb` compacts the list), so an `include:` with only comments is no entry (`include_null_is_none`, `include_null_item_dropped`). Otherwise D300 as written | the first draft recorded a cycle for `include: '*.yml'` in the main file and skipped every use, where GitLab runs | — |
| D300 amended: T28 checkpoint L4 | A glob with no match includes nothing in GitLab (`expand_wildcard_paths` returns an empty list, no error). pin records `no file matches` and marks the pipeline incomplete (class `follow`) on purpose: its view of the repository may miss committed files, so an unseen file could define or read any name (VD5). A deliberate divergence in the safe direction; the owner may veto it. Otherwise D300 as written | — | — |
| D303 amended: T27 final review L1 | A triggered primary root that no evaluated pipeline reaches (it triggers itself, or a trigger cycle among such roots) is kept in a `waiting` queue and evaluated after the other roots, as a Child (`trigger_cycle_still_evaluated`). Otherwise D303 as written | without it such roots are dropped and their `$` targets are unclaimed (the P-claim invariant V1d relies on) | — |
| D306 amended: T28 final review L5 | Trigger jobs take no `default:` (M5) and no job use (`trigger_job_has_no_uses`). A `$` target that a trigger job writes in `image:` or `services:` still gets an own-scope use (D308). GitLab rejects `image:` in a trigger job (`bridge.rb` `ALLOWED_KEYS`), so the use is harmless, and this follows P-claim's own-scope rule; an optional policy skip `job <k> is a trigger job` is the owner's call. Otherwise D306 as written | "trigger jobs have no uses" read as "no `$` target at all" | — |

D294–D318 are the V1b decisions, copied from the plan (`docs/plans/v1b-pipeline-merge.md` §C; D296, D300, D303 and D306 carry the review amendments as `amended` rows; D315 and D316 are written as the plan now reads). 

D280–D293 are the V1a decisions, copied from the plan (`docs/plans/v1a-tree-origins.md` §C; Reason = its Rationale, then its Rejected alternative). The rows named `amended` are the T22 final review's and T17 review's changes to D282, D283, D285 and D291, which the code now follows.

D132–D155 are the M8a decisions, copied from the plan (`docs/plans/m8a-helm-values.md` §C); the plan's §D, §E and §F references point into that plan.

D156–D182 are the M-D and M-P decisions, copied from the plan (`docs/plans/m-dp-defaults-projects.md` §C; D178 and D182 as amended by the orchestrator decisions recorded there).

D215–D241 are the M-O decisions, copied from the plan (`docs/plans/m-o-diagnostics.md` §C; the plan-review amendments H1, H2, M1–M4, L5, L7, N2 and the orchestrator calls are in the final wording; the columns map to Decision = the plan's Choice, Reason = its Rationale and Rejected alternative). D242 is the final review's decision on the JSON class sets.

D183–D214 are the M-C decisions, copied from the plan (`docs/plans/m-c-policy-trust.md` §C; D188, D191, D203 and D210 as amended there: D188 by T40 M2 — `pin.rules[i]` is the file index everywhere; D191 and D203 by the Lane A review, as the rows `D191 amended` and `D203 amended`; D210 as revised by T38 M1 — per cell of the selector grid). Off rows (D208) are decided once the location is known, after parsing; discovery-time skips keep their own reason under an off rule (helm_oci.rs `skip` D97 rows, `PinTarget::Unsupported`), as the Lane A review N4 recorded.

## 13. Owner answers

Open for the owner: retiring the oracle, decided after DF1 (D29).

| # | Question | Owner answer | Affects |
|---|---|---|---|
| O1 | What does "plugin disabled in Home Manager" mean? | **Not installed.** Enabling a plugin is a build decision, configuring it is runtime (§8.2). The owner runs with all plugins enabled, i.e. the cached default package; a subset is a local feature-trimmed build. A repo config can still stop a built plugin from running (`run = false`). **M5d: resolved as T-D11** (a repo table for an unbuilt plugin → notice, exit unaffected; an explicit request → exit 2; §8.2 as built) | M6 (HM module, package override), M5d (`run` key, "not in this build" handling), M5e' (global config) |
| O2 | values.yaml map image without a `digest:` key | **Always write `tag: "1.2.3@sha256:<d>"` by default**, opt-out `plugins.helm.values.tag-digest = false` (→ `skipped (no digest key)`). An existing `digest:` key is still filled instead (tag kept). Known risk, accepted: charts that use `.tag` in labels or `semverCompare` | M8a |
| O3 | Name, owner, Cachix, GitLab repo | Name **`pin-toolkit`**. Repo **`github.com/GRBurst/pin-toolkit`** (handle owner-confirmed 2026-11-11); the full-history push is **done**, pushed by the owner 2026-11-11 (repo created, `main` pushed; verified: remote `main` == `abcd5c5`). The GitLab mirror was also updated by the owner 2026-11-11. Cachix cache: **`grburst-pin-toolkit`** (`grburst-pin-toolkit.cachix.org`, public, Cachix-managed signing key `grburst-pin-toolkit.cachix.org-1:uq+dzxIgqZKNzUHyjnoqR7CnLmNRi9UpDwQb01pJJ0k=`), created by the owner 2026-11-12; `pin-toolkit` was not used. The GitLab repo **stays** (mirror) and additionally **hosts the GitLab test components/projects** used by the live component/include tests. Human prerequisites for M6 (the GitHub repo is done, 2026-11-11): the Cachix cache + `CACHIX_AUTH_TOKEN` secret, GHCR push rights. **M6 human steps (as built):** (1) create the **public** Cachix cache (done 2026-11-12: `grburst-pin-toolkit`, managed signing); (2) set the repository variable `CACHIX_CACHE=grburst-pin-toolkit` (the Cachix step runs only when it is set; there is no probe, D57); (3) add the secret `CACHIX_AUTH_TOKEN` (used on push events only); (4) after the first GHCR push, set the package `ghcr.io/grburst/pin-toolkit` public; (5) enable GitHub immutable releases and a `v*` tag ruleset; (6) the owner pushes the first tag (`v0.1.0` when decided) and checks the release, the attestations and the image (design §8); a failed release leaves a draft; the fix goes on main with a new version and tag (a re-run executes the tagged commit's workflow again, and a `v*` tag ruleset may block moving a tag); (7) the owner drops `- ci builds + cachix` from the local, untracked `TODO.md` (no task edits it). | M5f, M6, live GitLab tests |
| O4 | License | **`MIT OR Apache-2.0`** | M5f |
| O5 | (2026-11-10) Compatibility with pin-ci? | **None**: the tool has never been used in the real world. No legacy mode; goldens become snapshot tests; R1/R2 fixed in the restructure. Byte-exact edits stay a hard invariant. `pin-ci` only as a cheap plain alias, or dropped | §2, §6.5–6.6, §9, §11, D33 |
| O6 | (2026-11-10) YAML parser for discovery? | **Yes**, span-preserving, gated by a spike; edits stay splices. S2 result: adopt saphyr-parser with fix-ups | §6.9, D32 |
| O7 | (2026-11-10) Order and config scope | **Real use before Helm, smaller config first**: minimal binary → distribution → dogfood → G1/F3/M4b-2 → helm. Full layered config only as needed by the HM module | §7.1, §9, §10, D34, D35 |
| O8 | (2026-11-10) `Ctx` shape | **Lazy, feature-gated resolvers in pin-core**, no extra crates | §6.2, D36 |
| O9 | (2026-11-17) DF1 owner steps for gitlab.com | Before the first push: CI/CD and instance runners enabled on `GRBurst/pin-toolkit`; CI/CD configuration file left empty (default `.gitlab-ci.yml`); the project stays **public**; no CI/CD variables or tokens (`GITLAB_TOKEN`, `GITHUB_TOKEN`, `PIN_TOOLKIT_*` are not needed and would mask the job-token path). **Gate before the first push:** a CI Lint dry run (project CI Lint page, "Simulate a pipeline", or the API with a PAT with `api`) for `ref: main` and `ref: v0.1.0`; a rejected `spec:` header blocks every pipeline, including `dogfood` and `smoke` (code-review M3). Code reaches GitLab by the owner's direct push to `origin`; if that ever becomes a pull mirror, enable "Trigger pipelines for mirror updates". A pipeline can also be started by hand (Build → Pipelines → Run pipeline, `web` rule). After the first `main` push: `dogfood` and `smoke` green; `pin-report.json` summary pinned 0, ok 2, skipped 1, unresolved 0; the smoke log ends `smoke: OK`. On the next `v*` tag: `release-image` shows as delayed, then green (or Retry). If GitLab rejects the `spec:` header or the `$[[ … ]]` image: switch `release-image` to fallback B (D61) as a follow-up commit. After a release: `pin-toolkit --update .gitlab-ci.yml` bumps the dogfood image. Usage quotas: check per-job minutes after a week (estimate ≤ 1 min per job) | DF1, D60, D61 |

Owner answers on the config review (2026-11-14; `.superpowers/sdd/2026-11-14-config-review/owner-decisions.md`), built in K.
Principle (owner, O2/O7): once pin-toolkit has other users, every rename ships a "renamed to …" hint; K, with one user,
breaks old names without hints.

| # | Question | Owner answer | Affects |
|---|---|---|---|
| K-O1 | `--no-config`: skip the global file too (as built), or keep it (P §6.5)? | Keep as built: `--no-config` skips the global **and** the repository file; P §6.5 is fixed instead | K registry row `no-config`; V/P designs |
| K-O2 | Env renames `PIN_TOOLKIT_MOVED_*` → `PIN_TOOLKIT_MOVED_TAGS_*` | Yes. "This tool is only used by me, so we can just break it. Later we should have renamed hints" | D102, D103 |
| K-O3 | Milestone K (rename, registry, `config check`) before M7's user-visible parts, with P's `[pin]` scalar names | Yes; `[[pin.rules]]` stays in P's milestone | §10 order, D102 |
| K-O4 | A global-only `gitlab-host` key | Yes, personal global config only (repository or group file → error) | D109 |
| K-O5 | Configurable internal limits | Make configurable whatever a user may sensibly need (HTTP timeout, retries, backoff, budgets, helper timeout) with bounds; hostile-server safety caps stay fixed, each with its reason | D110, D111 |
| K-O6 | Env value leniency (`yes`/`on`, any case) | One parser per type in every layer: bools `true/false/1/0` any case, enums exact lowercase | D104 |
| K-O7 | Old `PIN_TOOLKIT_*` names | Break them (with K-O2): old file keys are unknown keys (exit 2), old env names fall under the unknown-variable warning; no hint machinery | D102 |
| K-O8 | Helm keys without effect (`values`, `helmfile`) | Remove until M8; keep their meaning and decisions recorded | D120, §4 H3/H4 |
| K-O9 | `concurrency` bounds | 1..=256, reject 0 | D105 |
| K-O10 | Schema for editors | A JSON Schema file at each release tag plus `pin-toolkit config schema` offline | D115, D116 |

## 14. Left to the builder

- Library picks: `ignore`/`globset` for walking, a hand-rolled `toml::Value` deep merge vs `figment` (no release since 2024-05), how the memo coalesces in-flight lookups, clap layout for subcommands plus argv[0].
- Exact toolkit human-output spacing, and the `config show --origin` format. ~~Optional JSON Schema for the config.~~
  **Done in K (D115, D116):** `pin-toolkit config schema [--global|--repo]`, committed schemas under
  `crates/pin-toolkit/schemas/`.
- Refining the default globs. Per-kind skip-reason wording (stable once released).
- Verify before coding: helm/helm#32133 status. The first helmfile release containing PR #2398 (may flip D23). GitLab `include:integrity`. Whether Helm's registry login falls back to `~/.docker/config.json`.
- Helm repo credential env naming (the global config binds URL → env var names; `repositories.yaml` is matched by URL).
- The shell tokenizer for C5: quotes, `\` continuations, `&&`, `;`, `|`, `X=1 helm`, `--flag=value`, value-taking vs boolean helm flags. As built: verified line alignment (D88).
- Snapshot tooling (`insta` suggested) and the redaction of mock-port URLs.
- Whether the `pin-ci` alias is kept (§6.6). The lazy-init primitive (`OnceCell` suffices).
- Filing the saphyr-parser quoted-span bug upstream; drop the re-scan once a fixed release is pinned.
- Whether `devShells.default` replaces devenv. Do not remove devenv without asking.
- ~~Hub API rate-limit handling (backoff or a clear `unresolved`).~~ **Done in DF1 fix batch 1 (D64):** 429/503 retried for every registry, token, Hub-API and GitLab request (≤ 4 attempts, `Retry-After` honoured up to 30 s, longer gives up at once, as Hub's hourly limit needs; else jittered backoff; 60 s wait budget; per-host cooldown); the final error text is unchanged.
- ~~DF1 (observed 2026-11-17, not fixed there): `include: - component: <host>/<path>@<ver>` is not pinned (G1, C3b; `crates/pin-gitlab-ci/src/discover.rs` asserts no targets for it). The DF1 smoke therefore pins a root `component:` fixture, not a pipeline. When G1 lands, change `ci/smoke/pins.yml`, the `pinned: 4` literal and the `has` lines in `ci/smoke/smoke.sh`.~~ **Done in G1 (D73):** the include form is pinned (literal hosts; `$`-hosts are `skipped (templated host)`); `ci/smoke/pins.yml` and `smoke.sh` now pin five (both forms).

### 14.1 Carry-overs from the code reviews (M5a–c: `.superpowers/sdd/2026-11-10-m5abc/code-review.md`; M5c-y below)

- **G1 review (`.superpowers/sdd/2026-11-13-g1/code-review.md`), for M4b-2:** ~~M2 — a component line that already has a trailing comment (`…@1.0.0  # keep this note`) loses the human-readable version on pin (C3/C4 rule; README documents it); comment-aware re-pin (`existing_comment`) should append the version.~~ Done in M4b-2 (D75: `…@<sha>  # keep this note  # 1.0.0`). L1 — the idempotence property counts `#`, so a duplicate ref inside one coalesced comment is not caught (snapshots catch it); if closed, count refs in `check_comments_present` (`crates/pin-gitlab-ci/tests/common/mod.rs`), no uniqueness rule (`# 1.0.0, 1.0.0` is legitimate). L3 — `pin_ci`/`failing_ci` in `crates/pin-toolkit/tests/credentials.rs` duplicate existing helpers. Nit — the inputs-untouched discovery test lacks the single-map `include:` form. Fixed in G1: M1 (`templated reference`), L2, L4, README nit.
- **M4b-2 review (`.superpowers/sdd/2026-11-13-m4b2/code-review.md`, D78):** done on branch `m4b2`: H1 + N1 (40-hex commit ids, no empty SHA), L1 (tag list ≤ 1000 pages and ≤ 64 MiB in total, bodies ≤ 8 MiB; first 100 pages, raised by `reg-tags-cap`), L2 (tag-list credential tests: `GITLAB_TOKEN` never on the untrusted host, a `[hosts]`-bound token only on its host), L3 (README "Behaviour changes (M4b-2)", D78), N2 (`order_by`/`sort` readable in debug lines), N3, N4 (any target on the line makes a version comment unattributable), N5 (deviation: not `%2E`-encoded as the review suggested — the URL parser treats `%2e` as a dot segment too — but not found without a request), N6 (`crlf_update_is_byte_exact`, a dedicated test instead of a fixture line, so no snapshot changes). **Open:** **Done (follow-up, branch `reg-tags-cap`):** the registry's `list_tags` (`crates/pin-core/src/oci/registry.rs`) has the same loud caps: ≤ 1000 pages (`tag list: more than 1000 pages`; first 100, raised to match Renovate), a `Link` next URL equal to an already requested URL → `tag list: paging loop at <url>` (registries page by `last=`, so a repeat is the loop signal; no increasing-number check), each body ≤ 8 MiB read in chunks (`tag list: response larger than 8 MiB`), all pages together ≤ 64 MiB (`tag list: larger than 64 MiB in total`; GitLab tag list likewise: ≤ 1000 pages, `more than 100000 tags`). Why: no silent truncation — oldest-first registries (GHCR, Quay, Chainguard) would hide the newest tags; Renovate reads up to 1000 pages for such hosts. Manifests unchanged. Tests: `crates/pin-core/tests/mock_registry.rs` (`list_tags_1000_pages_ok`, `list_tags_1001_pages_is_an_error`, `list_tags_paging_loop_is_an_error`, `list_tags_body_at_8_mib_is_ok`, `list_tags_body_over_8_mib_is_an_error`; unit: `list_tags_total_cap_is_loud`, `tag_list_limits` in `registry.rs`, `tags_total_cap_is_loud` in `gitlab.rs`).
- **M4b-3 security review (T13, `.superpowers/sdd/2026-11-13-m4b3/code-review-t13.md`, table in `security-review.md`):**
  done on branch `m4b3`: M1 (a candidate with a release dates as max(tag date, release date); releases fetched
  under the guard also for dated candidates; D83/D84), M2 (the registry's `Docker-Content-Digest` is accepted only as
  `sha256:` + 64 lowercase hex, `oci::image_ref::is_sha256_digest`, else `unresolved (malformed Docker-Content-Digest at
  {path})`; it was spliced into CI files verbatim — the D78 rule for images), L1 (403 on the release list names both
  fixes), L3 (`V1.2.3`, `release-1.2.3` are exact), N2 (`parse_rfc3339_unix` rejects signed fields), N3 (per-name max).
  **Carried:**
  - L2: GitLab pages (tags, releases, single refs) are parsed into a `serde_json::Value` tree; a page at the
    `response-mib` cap (32 MiB) can take about 0.5 GiB. Fix: typed `Deserialize` structs that skip unknown keys.
  - N1: `get_all_pages` reads every page before parsing (memory bounded by `limits.tag-list-mib`); after a
    malformed page k the later pages are still requested (same origin, same credential). Optional: a per-page
    parser closure to fail fast.
  - Residual (M1): an annotated tag **without** a release dates by its tagger date alone, which its author sets;
    `release_age.unknown` cannot see it. Only a server-set source would close it (none in the tag API).
  - Residual (L3): tags outside docker versioning (`1.2.3+build`, `release.1.2.3`) are `floating`, so a move is
    re-pinned quietly by default; a rule (`action = "block"`) covers known names.
  - Release pages with very long notes can hit `limits.response-mib` → `unresolved (releases: gitlab api: response
    larger than {N} MiB (limits.response-mib))`; escape hatch `release_age.releases = false` (plan Risk 3).
- **Before M8 (M1) — done in M8a (T2, D147):** `run::pin_file` checks overlap only between findings. Validate each finding's own splices (start ≤ end, no self-overlap) and mark the finding `unresolved` instead of panicking in `edit::apply` or corrupting the file.
- **Done in M5d (M3):** D38 enforced: the raw clients and their constructors are `#[doc(hidden)] pub` only under pin-core `test-support` (fadf5c3), checked by `scripts/gate.sh` (761c591, review-2 L8); `RegError: Clone` for the memo (L4, 4ffff5f).
- **Done in M5c-y:** R1 combined comment in byte order, not scan order (L1, 3a329b1; `run::ordered_splices` orders the splices by `(line, first edit offset)`, rows keep finding order); the missing overlap and lazy-resolver regression tests and the span-based byte-exact check in `tests/common/mod.rs` (L7, d5f4d58 and 3a329b1; `check_spans` ties every replacement to exactly one discovered span and checks the comment in byte order).
- **Done in M5d (L3):** one `LineIndex` per file via `plugin::Source` in `Plugin::resolve` (7217e37).
- **Done in M5d (low):** edits of non-pinned findings are never written (L2, 92c4051); fallible `try_new` client constructors, construction errors cached (L5, 4ffff5f); no `PartialEq<&str>` on `Status` (L6, 968c3ae); one GitLab host set, `GitlabCi` a unit struct (L9, aa2a0c5); kind-id constants and no `unreachable!` in `policy.rs` (L10, N5, cdc717e). L8 (the combined comment on a partially pinned flow line lists only the pinned refs) is documented in the README ("What gets skipped").
- Done before merge (M2): public `Ctx::env()` removed (89f7ffe).
- **From the M5c-y review (`.superpowers/sdd/2026-11-10-m5cy/code-review.md`), L3, done in M8a (T5, D140):** an implicit-null span is a marker, not an insertion point (block: AT the key's `:`, corrected in M8a T23: `text[s] == ':'`, yaml.rs `empty_plain_value_has_empty_span`; flow: at the next token). **Never splice at an empty span.** H3 fills an existing `digest:` key; if that key is null (`digest:` with no value), M8a needs an insertion position (e.g. the byte after the key's `:`) as an extra field on `ScalarRef`. `digest: ""` and `digest: ~` already work.
- **For M8a/M8c (L3, masking limits), done in M8a (T3, T4, D141; the `"}}"` limit is documented in §6.9):** `mask_templates` pairs a `{{` inside a YAML **comment** with the next `}}`, even lines later: `# a {{ comment\nimage: {{ .x }}\nb: c` loses `image`. A `"}}"` inside a template string ends the mask early, which gives a parse error. Known limitations; handle in M8a (mask comments out first, or tokenise the template) or document them.
- The rest of the M5c-y review fits M8 as is: `parent` groups `image: {repository, tag, digest}` and Chart.yaml `dependencies[*]`; `doc` and per-document paths handle multi-document values; `Tagged`/`Alias` are not targets; `templated` exists (M1 fixed before anyone consumed it). The `policy.rs` `unreachable!` nit is fixed in M5d (N5, cdc717e): callers pass the destructured fields.
- **Done in M5d (review `.superpowers/sdd/2026-11-10-m5d/code-review-1.md`):** registry bearer tokens keyed by `(host, realm, service, scope)`, never replayed to another host (H1, 7d28c82); the repo-only `RegistryClient` tag-list cache removed, the per-run memo is the one cache (M1, 750ccc9); L1–L6 and N2 too (`.superpowers/sdd/2026-11-10-m5d/fix-review-1.md`).
- **M5d review N1, open:** `Selection` derives `Default` = empty `KindSet` = scan nothing, so a `..Default::default()` would silently disable every kind; drop `Default` (keep `From<KindSet>`).
- **M5d review N3, documented (README, `ignore`):** an `Unsupported` include ref's ignore key is just the ref, so `ignore = ["g/p@*"]` still leaves its `skipped (block scalar)` row; carrying `project` on `Unsupported` stays an option.
- **Done in M5d (review `.superpowers/sdd/2026-11-10-m5d/code-review-2.md`, log `impl-review2-t26-t31.md`):** M1 and M2 walk fixes (30fc42c), M3 plan amendment (dbd39ec), L1 + N3 empty/trimmed id lists (99aa62d), L2 globs of every plugin table (b20b918), L3 walk errors (e7e83cb), L4 usage says `pin-toolkit` (045b4d2), L5 tests (53bdf23), L6 host syntax (f637f21), L7 `plugins` keyset (d7aa4cc, D46), L8 `scripts/gate.sh` (761c591), N1 one display rule (11f321d).
- **M5d review-2 N2, open:** `#[allow(dead_code)]` on the whole `pub(crate)` modules without `test-support` (`crates/pin-core/src/lib.rs:8`, `crates/pin-core/src/oci/mod.rs:11`) also hides genuinely dead production code; narrow it to the test-only items (`Creds::load_from`, …).
- **M5d review-2 N4, open:** `enable::Plan.plugins: Vec<(&dyn DynPlugin, Selection, GlobSet)>` should become a named struct once per-plugin data grows (M7+).
- **Done in M5d (final review `.superpowers/sdd/2026-11-10-m5d/code-review-final.md`, log `fix-final.md`):** M1 an invalid `CI_SERVER_HOST` is fatal before any request, `valid_gitlab_host` moved to `pin_core::run` and `GitlabEnv::from_vars` checks it, + N5 tighter host syntax (2b90bcf); L1 an explicit out-of-root file is claimed by the directory rule, order-independent dedup (7cd4d1b); L3 `plugins` notes an unbuilt `only` plugin instead of exit 2 (f7a3ca7); N1–N4 docs, about text, walk-error test guard and root skip (782e91d); L2 a failing `cargo tree` fails the gate, + N6 `--locked`, `*.snap.new` and tests-changed-`crates/` checks (d38b71d).
- **Carry-overs of the M5d final review:**
  - **Done in M5e' (reviews `.superpowers/sdd/2026-11-11-m5e/`):** the configuration for an out-of-root directory is the cwd repository's, not that directory's own `.pin-toolkit.toml` (documented in the README); the §7.3 `not trusted for credentials` message (D45) is implemented; review-1 N1 (drop `Selection: Default`, keep `From<KindSet>`) and review-2 N2 (module-wide `allow(dead_code)` narrowed to the test-only items) are fixed. Review-2 N4 (named `Plan` entry struct) stays for M7.
  - **Later milestones (M5e' reviews):** ~~host normalisation — host keys, `GITLAB_URI`, `CI_SERVER_HOST` and `--gitlab-host` are matched case-sensitively today (ASCII-lowercase them)~~ **Done (branch `host-norm`, D99; review `.superpowers/sdd/2026-11-14-host-norm/code-review.md`, L1–L3 fixed).** Open lows of that review: L4 "already normalised" is an unenforced invariant (`GitlabEnv` fields are pub, `Ctx::with_gitlab` stores the primary as given; mismatches fail closed — a `HostName` newtype would enforce it); nits: `net/tls.rs` keeps its own `to_ascii_lowercase` instead of `normalise_host`, `normalise_key` strips only a lowercase `https://`/`http://` (`HTTPS://GHCR.io` never matches, as in podman), helpers are asked with the lowercased host (a login stored under `GHCR.io` may answer nothing), `host_cas` errors name the lowercased key while the relative-path error names it as written. Open: `Loaded::env_primary` in `config show` duplicates pin-core's primary-host precedence (could be exposed by `GitlabEnv`); ~~`config show` keys are not round-trippable (dotted option sub-keys are printed unquoted; the printed kebab keys differ from the file keys).~~ **Resolved in K (D117):** `config show` prints TOML with the registry names.
  - **DF1/M6:** the walk-error policy in practice (an unreadable, un-ignored directory, e.g. a root-owned docker volume under the repo, makes every run exit 2; collect feedback, document `.ignore` as the workaround); run `scripts/gate.sh` in the flake checks/CI (it is `--locked` now). **Resolved in M6 (D51):** the gate legs run as flake checks (`scripts/nix-check.sh` locally, the `nix` job in CI); `scripts/gate.sh` stays the developer's cargo gate. The walk-error item stays open. The gate prints the `--no-default-features` test count but does not compare it with the previous one (main: not added).
  - **M7:** multi-plugin human lines, walked files claimed by 2+ plugins and per-plugin JSON errors are exercised only with fake plugin ids until a second plugin exists; add end-to-end rows then. **Done in M8a (T18):** helm is the second plugin; `crates/pin-toolkit/tests/helm_values.rs` covers two plugins (human and JSON), a walked file claimed twice (exit 2) and an explicit one (exit 2 before the run).
  - **Before M8:** per-finding splice validation (the first item of this list): done in M8a (T2, D147).
  - **M6 close-out, later (not in M6):** A-L3 static dependency size (a `pushFilter` for the static deps closure, and the Cachix budget); the strip decision (the binaries keep `.symtab`; a full strip saves 22% and drops backtrace symbol names; owner decision, §8.1); N3 per-architecture attestations (only the index digest is attested today, §8.4); N5 environment-scoped secrets (move `CACHIX_AUTH_TOKEN` into an environment restricted to `main` and `v*`, D57); the plugin-order canonicalisation in `nix/package.nix` (`lib.naturalSort (lib.unique plugins)`) is untested with more than one plugin, because only `gitlab-ci` exists. **Done in M8a (T19, D150):** `trimmed` expects `passthru.plugins == [ "helm" ]` and a two-plugin order assertion exists.
- **M8a close-out (T23; D132–D155; plan `docs/plans/m8a-helm-values.md`, §Orchestrator notes after T22).** Open after M8a:
  - O2 (§13) semver risk, accepted and still open for charts WITHOUT a digest key (e.g. a chart that semver-parses `.tag` into a CR `version`). kube-prometheus-stack, the named example, is handled through its `sha:` key (D146). README (M8a) and this section say so.
  - T22 final-review findings left open (review `.superpowers/sdd/2026-11-09-pin-toolkit/m8a-final-review.md`, fixes-first; fixed ones: `M8a.T22-fix`):
    - L3: the `global.imageRegistry` guard is per file (a `values.yaml` map with `global.imageRegistry` set only in `values-prod.yaml` is pinned; README sentence and D138).
    - L5: `values.rs` ≈ 790 production lines; `target_start` has an `unreachable!`; split into `values/{facts,map,string}.rs`; `path_of`/`parent_of` belong in pin-core `Node`.
    - L6: nix runs no tests for the `--features helm` and `--features gitlab-ci` legs (checks.nix runs only nextest all-features and no-default).
    - N1: merge process; main has docs commits after the merge-base 4992f2e, so review with a three-dot diff.
    - N2: `image: nginx@sha256:<d>` gets `no tag; the chart may supply it`, which is misleading for strings.
    - N3: cilium `useDigest: false` (README Limits).
    - N4: H2 writes have no D148 charset guard (security review N3).
    - N5: `Selection.tag_digest` is a helm option in a core struct (typed per-plugin options).
    - N6: duplicated path in the walked-conflict stderr (T20 N4).
    - A `#` comment line between a value and a deeper template line ends the M1 run (YAML forbids comments inside plain scalars; such a file is invalid for Helm). The H1 fallback is refused when a template sits in a mapping key (`a{{ .k }}: v`); the masked error stands.
  - Spot-check of the T22 fixes (`.superpowers/sdd/2026-11-09-pin-toolkit/m8a-final-fix-spotcheck.md`, merge): L1 a `#` comment line after an EMPTY value ends the `masked_empty` run (`digest:\n    # c\n    {{ .d }}` gets a digest inserted; Helm rejects that input anyway); L2 the P-helm property only checks that fixtures still parse unmasked, not that the unmasked value at each edited path is unchanged (misses the `string:` continuation shape). Nits: a refused fallback shows the masked error, not the real cause; `<<` plus the ingress-nginx shape gives two rows; the fallback also runs on internal walker errors; docs explain templating in Go-render terms in one place and plain-YAML terms in another.
- **DF1 fix batch 1 (design `.superpowers/sdd/2026-11-12-df1-fixes/design.md` §10, plan `docs/plans/df1-fixes-1.md`), not done by design:**
  - A `[hosts."<h>"] kind = "oci"` credential binding (`username-env`/`password-env`), if ever added, sits **above T1** (§7.3 tier table).
  - Cross-file specificity merge (a more specific key in a later file) is not done, by design (D67). Revisit only on demand.
  - Retry on transport errors and other 5xx (502/504) is not done (D64).
  - "Give up on a host for the rest of the run after its first give-up" (plan review L5) is not done; the worst case (3 retry waits within the 60 s budget plus 4 × the 30 s client timeout per request) is in the README Rate limits section.
  - Credential helpers on Windows (`.exe`, `PATHEXT`) are unsupported. containers `registries.conf` `credential-helpers` is not read.
  - Killing a timed-out helper's process group (needs libc; D72).
  - Host `auths` keys beyond the exact spellings are ordered by raw key, not file order (serde_json `preserve_order` is off).
  - A `walk.root` config default (repo-root walk per repo or user) is not added; `--repo-root` is CLI only (D62).
  - Manual test: real helpers (`desktop`, `pass`, `secretservice`, `gcloud`, `ecr-login`) under the `HelperEnv` allow-list (a missing variable shows as `exit status 1` in `--debug`) and a real ACR refresh token. Wiremock and script helpers cover only the protocol.
- **DF1 code-review nits, open** (reviews `.superpowers/sdd/2026-11-12-df1-fixes/code-review-m3.md`, `code-review-m4ab.md`, `code-review-m4c.md`, `code-review-m5.md`, report `report-m4c-fixes-m5a.md`):
  - *Retry (m3 N2, N3, N8):* public `RetryPolicy` knobs can panic with a custom policy (NaN jitter in `backoff`'s `mul_f64`; `clock.now() + wait` overflow with a `Duration::MAX` budget or cap); unreachable from the toolkit, fix with an `is_finite` guard and `checked_add`. An IMF-fixdate before 1970 counts as unparseable (backoff) instead of "past date = 0"; harmless. The shared cooldown removes the jitter: waiters on one host wake together; acceptable at concurrency 4.
  - *Error texts (m3 N7, m4ab N7):* `token endpoint returned {status} at {realm}` and `token response has no token field: {realm}` echo the realm with its query (the debug lines redact it): use `redact_url`. `token response unreadable: {e}` / `token response is not JSON: {e}` embed reqwest/serde texts; serde never quotes the input (pinned by `tests/debug.rs::failure_paths_leak_no_secret`).
  - *Tests (m3 N5, m5a report):* `tests/retry.rs::transport_error_line_has_no_url_query` binds port 0 and drops it, so a parallel MockServer may take the port; use `127.0.0.1:1`. No pin-core test asserts the `{label} auths["{key}"]: unusable entry` debug line.
  - *Credentials (m4ab N1, N4, N6, N8; m5 N4):* `cred_id` is built from the lossy `printable(raw)` key; build it from the raw key (`{tier}\0{label}\0{raw}`), unreachable today. `term::is_invisible_format` misses U+0600–0605, U+06DD, U+070F, U+08E2, U+110BD, U+110CD, U+13430–1343F, U+1BCA0–1BCA3, U+1D173–1D17A, U+E0001, the tag block U+E0020–E007F, and U+2028/2029. After a same-host http → https upgrade the authenticated retry targets the original http URL; unreachable (bases are https, `base_urls` is test-support only). `is_docker_hub` omits `registry-1.docker.io`, so `registry-1.docker.io/alpine` looks up `docker.io/alpine`, not `library/alpine` (pre-existing). A raw `auths` key is printed verbatim in `creds` lines (only made printable): a hand-written `https://u:p@host/v1/` key prints its userinfo; route URL-like keys through `redact_url`.
  - *Helpers (m4c N1, N2, N5, N6; m5a report):* the PATH probe (`is_exec_file`) runs on the runtime thread outside the helper timeout, so a hung network mount in PATH stalls the run (Docker's LookPath too). A helper that answers but leaves a background process holding stdout loses its answer and times out after 30 s (Docker would hang); the README could say so. Absolute PATH dirs, `HOME` or `DOCKER_CONFIG` inside the scanned repo (e.g. `CI_PROJECT_DIR/bin`, direnv `PATH_add`) make the repo trusted; no filtering. A dropped lookup future leaves its `OnceCell` empty, so a later lookup may run the helper again; unreachable (futures are joined, never cancelled). The helper debug line prints `{server}` unbounded, also in the over-1 KiB refusal (neutralised by `Trace::emit`, still unbounded).
  - *Toolkit (m5 N3, N5, L5, P1):* ~~`PIN_TOOLKIT_DEBUG` is parsed twice (`env::layer` and `run_mode`); carry the bool in `Loaded`.~~ **Closed in M-O (D231):** parsed once into `Layer.debug`/`Effective.debug`. ~~`show.rs` hard-codes `id == "gitlab-ci"` for `image-paths`.~~ **Resolved in K (K.T16):** `image-paths` is shown for the plugin the registry names. `image-paths` are validated at load and parsed again in `enable.rs` (`expect` since review M5 L5); parse once and carry `ImagePaths` in `PluginLayer`/`Effective`. `config show` quotes values as TOML, which escapes controls but lets bidi characters through; a fatal error text is escaped per line, so a raw newline inside a value still splits it.
  - *Tests (M5b note):* the toolkit tests write their scratch repositories under `crates/pin-toolkit/.tmp` (`tests/support`, from `CARGO_MANIFEST_DIR`; git-ignored), not under `target/` as the plan invariant says; move them to `CARGO_TARGET_TMPDIR`.
- **F3 (TLS trust, D74), not done by design or left open:**
  - reqwest still reads the proxy variables (`HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`, …) from the process env itself
    (pre-existing; the only remaining process-env read below the binary edge besides the platform-store fallback of D74).
  - An empty process `SSL_CERT_FILE` is unset for the env map, so `rustls_native_certs::load_native_certs()` runs and
    loads the path `""` itself: only the bundled roots are trusted (debug `tls roots: : missing`). A non-UTF-8 value is
    missing from the env map and then honoured by the same loader. Removing this residual needs an own platform probe
    (openssl-probe's locations without its env lookup on Linux; Security framework on macOS); not done. Until then
    the roots line names its source `the platform store (or the process SSL_CERT_FILE/SSL_CERT_DIR)` (review L5).
  - `NIX_SSL_CERT_FILE`, `REQUESTS_CA_BUNDLE` and `CURL_CA_BUNDLE` are not honoured (only passed to credential
    helpers); DER `ca-file`s are unsupported (PEM only).
  - A `ca-file` is per host **name**, not per port: `[hosts."r.example:5000"]` also covers `r.example:443`. IPv6
    literals cannot be `[hosts]` keys (`valid_gitlab_host`), so no `ca-file` for them.
  - Client certificates (mTLS) and certificate pinning are not supported.
  - Docker Hub: a `ca-file` applies to the host name connected to (`registry-1.docker.io`, `auth.docker.io`,
    `hub.docker.com`), never to the canonical `docker.io` key, which is not mapped (review L1: documented in the
    README instead; mapping one key to three names would widen a CA's scope silently). A self-signed `CA:TRUE`
    server certificate as its own `ca-file` is refused by webpki (`CaUsedAsEndEntity` → `TLS: invalid
    certificate`); README note only, no dedicated phrase (review L3).
  - aarch64-darwin (review L6): the new native dependency `security-framework` (keychain loader of
    `rustls-native-certs`) is only evaluated locally (`nix flake check --no-build --all-systems`); this machine has
    no darwin builder (`nix build .#packages.aarch64-darwin.default` cannot run here). The first `macos-15` CI run
    builds and tests it, including `private_ca_untrusted_by_default` against the real keychain loader. Watch it.
  - Test fixtures (review nit, not done): `TestCa` exists twice (the `net::tls` unit tests and
    `tests/tls_support/mod.rs`), and pin-toolkit's `tests/tls.rs` includes pin-core's `tests/tls_support` by a
    cross-crate `#[path]`. The fix is a pin-core `test-support` module (`pin_core::testing`: `TestCa`,
    `tls_proxy`) with rcgen/tokio-rustls as optional deps of that feature; `scratch()` uses
    `CARGO_TARGET_TMPDIR`, which a lib build does not have, so it stays per test crate. Deferred: it changes
    pin-core's feature set (feature-matrix and D38 checks) for a test-only nicety.
  - ~~The host-normalisation carry-over (M5e') still applies to the other `[hosts]` uses; the `ca-file` lookup is
    already case-insensitive.~~ **Done (D99).**
- **Follow-up: `doctor` subcommand (owner, 2026-11-14; not scheduled).** A read-only self-check that explains
  why a run would fail before it does: which config layers were found and loaded (global, group, repo, env, CLI)
  and whether they parse; which `[hosts]` bindings exist and whether their named env vars are set (names only,
  never values); which credential source would answer per host (env, named auth file, default auth file,
  credential helper) without printing secrets; TLS roots in use (`SSL_CERT_FILE`/`SSL_CERT_DIR`, per-host
  `ca-file` readable); the GitLab primary host and its source (`--gitlab-host`, `PIN_TOOLKIT_GITLAB_HOST`,
  `GITLAB_URI`, `CI_SERVER_HOST`); remembered remote-read answers (state file, V/P designs). Network probes only
  behind an explicit flag (e.g. `--online`: one anonymous/credentialed ping per configured host). A local
  Helm-version probe is out of scope: Helm runs in the CI job image, not where pin-toolkit runs; a lint that
  warns when a job's `image:` is a Helm image with a tag below 3.18 is a separate idea (M7 owner decisions,
  `.superpowers/sdd/2026-11-14-m7/owner-decisions.md`). Scope input: the config review
  (`.superpowers/sdd/2026-11-14-config-review/review.md`).
  Deferred by K: the config review's `doctor` section (review.md, 2026-11-14: offline by default, never prints a secret, network checks only with `--online`, distinct exit codes) is the input for this follow-up; K builds no `doctor`.
- **K (config consolidation; plan `docs/plans/k-config-consolidation.md`, security review
  `.superpowers/sdd/2026-11-14-config-review/security-review.md`: 0 H, 1 M, 5 L, 6 N):**
  - M8b: credentials are never sent to an `http` alias URL; an `http` alias with a credential source is refused with a clear reason (K, orchestrator decision 6).
  - Security review N3, accepted (not fixed): the network knobs are bounded but generous; at the maxima one
    request can wait about 11 h (10 attempts × 3600 s timeout + 3600 s budget). Reason: every knob is already
    bounded, the worst case needs an explicit global or env setting by the machine owner, the defaults stay
    4 × 30 s + 60 s, and a 600 s cap would change a registry bound (schema, HM module, docs) for no
    trust-boundary gain.
  - Open for the owner (K decision 20, security review M1): the CI rule of D109 (global `gitlab-host` ignored
    when `CI_SERVER_HOST` is set) was decided by main; the owner may veto it.
  - Open (K decisions 19/20, implementer calls kept): helm alias names are not restricted to a character set,
    only control characters are rejected (names may be echoed, D125); `npm_` is not a secret prefix (not in
    decision 20).
  - M7 follow-up on rebase (K plan §I.1, 9 items): the M7 T23+ implementer rebases onto K first and names keys
    through `pin_core::keys::name` (e.g. `PIN_RELEASE_AGE_UNKNOWN` in the T8 text); `tests/key_names.rs` fails the
    merge on old names.
  - Variables/projects-policy designs (V/P): the alignment with K is on branch `vars`, rev 8.2 (K.T25:
    e603723, 3ba9ed3); the conflicts it leaves for the owner (verbosity levels, one help-notice constant, `CI` vs
    `CI_SERVER_HOST` as the CI signal) are listed in `.superpowers/sdd/2026-11-12-variables/design-r82-k-changes.md`.
- **M7 close-out carry-overs (plan `docs/plans/m7-helm-oci.md`, reviews `.superpowers/sdd/2026-11-14-m7/`):**
  - L4 (reference grammar, review T1–T8; N5 of the M7 final review relabelled it): `chart.rs::component_ok` (the OCI component rule of charts) rejects `a__b` and `a--b` (`unparseable reference`, nothing written) — kept fail-safe, §G.1 of the plan.
  - `chart_versions` keeps the registry's list order; Helm's `Tags()` sorts descending. M8b sorts descending before the list feeds constraint matching (Helm takes the first match of the sorted list).
  - `ChartRef` is lowercase-only (host and repo). Mixed-case support, if wanted later: store as written, normalise only the lookup and memo keys (`normalise_host`), for `ImageRef` and `ChartRef` together.
  - L3 (review T16–T22): the exact-parent rule of D97 over-skips third-party charts that share the namespace of a pushed chart (`helm push x-1.0.0.tgz oci://h/ns` also skips `oci://h/ns/other`); kept by design, visible as `skipped (pushed in this pipeline)`; README names it. Optional refinement: restrict to `dest/<name>` when the push argument is a literal `<name>-<semver>.tgz`.
  - Not detected as pushes (N4, README): `helm cm-push`, `oras push`, `sudo helm push`, `bash -c "helm push …"`; pushes in another file of the pipeline (plan review M3; a run-level pre-pass is a possible follow-up).
  - N3 perf nits, not changed: `ScalarMap::range` searches its segments linearly (a 16 k-line block takes 0.17 s; binary search on `dec` would do) and the push post-pass is O(targets × dests) (8 k pushes + 8 k pulls take 0.6 s; a `HashSet` would do).
  - Quadratic splice guard (T16–T22 review L1): `guard_edits` re-scans the whole file once per edited chart (`yaml::scan`). After the fix-up (the original-text scan removed) resolving one file of N `helm pull` items takes 2.7 s at N = 1000 and 42 s at N = 4000 (release build). Still quadratic; if real files need it, carry the new scan across items or cap targets per file with a fail-closed `unresolved`.
  - Review nits n1/n4 applied (`:latest` and other non-exact ref tags → `skipped (version range …)`; a digest-only ref with `--devel` is `ok`); n3 declined (the chart manifest stays under `limits.response-mib`, D79).
  - Open for the owner: the Helm ≥ 3.18 requirement (plan review H1, D23, D90) was decided by the orchestrator; the owner may veto (the alternative is the digest-only `@sha256: --version` form, which needs a `--version` token inserted).
- **M-D/M-P close-out (T19; D156–D182; plan `docs/plans/m-dp-defaults-projects.md`; final review `.superpowers/sdd/2026-11-09-pin-toolkit/m-dp-final-review.md`, fixes-first).** Review L1 (README "Behaviour changes (projects)") and L2 (`config.repo-file` "at each project root") are fixed in M-P.T17a. The explicit-path carry-over (§7.1) is resolved by M-P. The `show.rs` defaults carry-over was already resolved by K/M8a (`show` iterates `KNOWN`); M-D moved the remaining default literals to `defaults.rs`. P §17 rows M-D and M-P and V §15.1 rows 2–3 are marked built. Open after M-P:
  - N1 (for M-G): a non-regular `.pin-toolkit.toml` bypasses the owner check (`config/mod.rs` `root_layer`: `regular && owner_checked && …`): a foreign directory is read and fails (exit 2), a FIFO blocks in `open` (BASE had the same hang). Direction: open with `O_NONBLOCK|O_NOFOLLOW` and treat a foreign non-regular entry like a foreign file. Only someone who can already plant files in the walked folder can use it.
  - N2: `repo_bypassed` (`--no-config`, `--config`) parses the committed file by path without the owner check, so a bypass can name a file the run would have ignored. Direction: skip or qualify the message when the owner check would ignore the file. Keys only, never a value.
  - N3 (accepted, D169): notices and `PIN_TOOLKIT_…` weakening lines come from every collected project, D177 only from routed ones. Stderr only; the statements are true.
  - N4: a project whose only claimable files are conflicts of two or more claimants (custom overlapping nested `files` globs) is not in `projects`, yet its errors exit 2 and its claimant may widen `plugins`. Recorded only.
  - N6 (accepted): a dangling `.git` symlink does not make a project (`exists()` follows links); P §5.1 says "a `.git` entry of any type". Conservative for the owner check.
  - L3 (accepted, orchestrator decision on the T11 review): when the start plan enables no plugin and a nested config fails, the run is fatal (exit 2, stdout empty, stderr names the file). `README` "Config errors are per project" states it (N5, fixed in M-P.T17a).
  - No per-project error count: a config-error project appears in `projects` with a zero summary and no `error` count (T12 option not taken, orchestrator: "if cheap, else §14.1").
  - ~~T15 `run = false` note: `plugins.{id}.run = false: nothing ran for it` comes from one project's plan and can be untrue in a group run where another project ran `{id}`.~~ **Closed in M-O (D227):** the notice is a structured `warning:` decided after the run, printed only when no project ran `{id}`.
  - T11 L2 (accepted, documented): a host bound in the global `[hosts]` keeps its token for the lookups that any project's files trigger; no token reaches an unbound host; README "GitLab hosts" bullet.
  - Owner check (D178, D182) for M-G: the symlink refusal and the §6.4 config-error form reuse `config::owner_of(&File)`. `lstat` versus `stat` of `.git` needs a second uid (not automated). Non-Unix reads the file. `rustix` is a direct unix-only dependency (Q1): no new crate in `Cargo.lock`, no `unsafe`, `cargo deny` green.
  - Manual checks (plan §J), still open for the owner: (1) `pin-toolkit --dry-run --json` in a real group folder (e.g. the df1 group checkout) and in two of its repositories, comparing rows per repository; (4) timing on the largest group folder; (5) a real foreign owner (`sudo chown nobody` on a loose `.pin-toolkit.toml`: expect the warning and an ignored file) and the aarch64-darwin build (`rustix::process::geteuid`). Checked by the T18 reviewer in scratch: (2) a real `git submodule add` and `git worktree add` are projects and `.ignore` hides the submodule; (3) a symlinked `.git` is a project.
  - `config show [PATH]` stays deferred (PD14): `config show` shows the cwd's project.
- **M-C close-out (T41; D183–D214; plan `docs/plans/m-c-policy-trust.md`; reviews `.superpowers/sdd/2026-11-20-mc/plan-review.md`, `.superpowers/sdd/2026-11-09-pin-toolkit/m-c-security-review.md`, `m-c-final-review.md`).**
  - **Closed by M-C:** the P §17 items assigned to M-C: the hidden policy defaults of pin-core (`Default` on `UpdatePolicy`, `AgePolicy`, `Undated`, `MovedSpec`, `MovedPolicy`, `Ctx.update`, `KindSpec::default_on`: D159 second half, D198, T30); `plugins.<id>.kinds` and `--kind` (D159, T33); `image-paths` parsed once at load (D207, T16); `config show` escapes invisible format characters (D207, T28); plan §L L5 (a repository rule weaker than the guards, e.g. `{ whose = "third-party", min-age-days = 0 }`: done in M-C as T36a / D210, not deferred to M-G/M-O; revised: only a nested project's rules warn, against the start project's value per cell of the selector grid); plan §L L2–L4, L6–L8 as decided there; Lane A review M3/L4 (D191 amended, D203 amended), N4 (discovery-time skips keep their own reason under an off rule, D208), N5 (see below).
  - **Deferred, with owner:**
    - L1 (plan §M): `--no-variables` (PT-C14) → V1d (D288).
    - L9 (T38 security review L1, residual risk): PD44 is not built: in CI the global config at the default path (e.g. a shell-executor runner's `HOME`) still applies, the trust keys included (`trusted-registries`, `trust-gitlab-registry`, `own-path-api`, `[hosts]` `registry`/`remote-reads`/`remote-read-paths`); only `gitlab-host` is dropped under `CI_SERVER_HOST`. Surprise, not escalation (the runner admin owns that `HOME`) → M-G (PT-C24, plan §E).
    - T38 L2, FIFO swap race (low): `git::origin` stat-checks each git file, opens it once and `fstat`-checks a regular file of at most 1 MiB, but a file swapped for a FIFO between that check and the open can still block the open (a race before the open); low, because `.git` is owner-checked, so only its owner or root can do it → recorded, no owner assigned.
    - Lane A review N5, residual risk: the origin comes from the `.git/config` of the scanned directory and is believed (P §11.2 "environment input is trusted"). It is now read only when the `.git` entry, the gitdir and the common dir are owned by you or root (T38 M2, T40 L1: `config::git_trusted`); a checkout or unpacked archive you own that names another origin still makes that origin's registry path on the primary host "ours". Documented in README Trust.
- **M-O close-out (T30; D215–D242; plan `docs/plans/m-o-diagnostics.md`; reviews `.superpowers/sdd/2026-11-20-mo/plan-review.md`, `mid-review.md`, `final-review.md` (verdict merge; L1–L3, N1, N4–N6 fixed in `M-O.T29 fix`), reports `mo-*-report.md`).**
  - **Closed by M-O:** m5 N3 (debug parsed once, D231); M-P T15 (`run = false` note, D227); P §10.1–§10.6 in full (levels, `-q`, global `verbosity`, `summary` pair, structured stderr order, JSON `warnings` and `reason_class`, the summary block, quiet rows); V §15.1 row 5 and P §17 row M-O are marked built.
  - **Deviations accepted (all recorded in the plan and the commit bodies):** (1) D216: no `Diagnostics` handle in `Ctx` — M-O has no pin-core producer; the toolkit owns the one `Diagnostics` (P §10.3 says "shared through `Ctx`"). (2) P §10.2 trust note texts: M-C's texts are kept (plan §L O10); PT-V14 is `moved_tag_classes` in `moved_tags.rs` (O12). (3) P §10.6 explanation texts: `error` and `policy` reworded (D241: `error` also covers `internal:` rows, `policy` release-age holds), and `trust` differs from P's example text (allowed by P §17, plan review L5). (4) D225 as amended by D235: a fatal after the config fold renders at the folded level, a fatal before it, and `config check`/`config schema` (D226), at `early_level` (`--debug`/`-q`/`-v`, else default; tested by `early_level_filters_prefold_output`). (5) The summary block is a header plus one line per class (not a fixed three lines). (6) `--debug` now also shows the verbose-only notes (debug ≥ verbose, PD26); every `-v` run gains one `note: project {display}: group none; repo {file|none}` line (D233), which changed the line set of 11 existing tests (R-ORDER, orchestrator (a)). (7) Three existing tests asserted `!stdout.contains(<warning text>)` on a `--json` run, which now lists the warning in `warnings[]`; the assertion moved to `results`. (8) D238: `Finding`/`Status` stay pub-field types; a source scan (`skip_sites.rs`, exact hit list) covers the direct writes.
  - **Residuals (recorded, not fixed):** N7 — a valid `PIN_TOOLKIT_VERBOSITY=quiet` is ignored when another environment variable makes the fold fatal (the warnings print at `early_level`, D225). N8 — D238: a release build that falls through a skeleton placeholder ships an `unresolved` row without `reason_class` (the summary header still counts it); the debug assertion and `every_skip_has_a_class` guard the corpora only. Project-scoped warnings carry the project only inside `message` (S4/S6/S7/S8, S14; N3; a `project` key is additive later). `debug_overrides_quiet` asserts the warning, the note and the stdout rows but no `debug:` line (its fixture reaches no policy decision; the mutant "debug trace off under a global quiet" is covered only by reading). Live-mode interleaving of debug lines and the tail holds by construction, not on a real terminal; the block's readability in a real CI log and the HM module in a real activation are manual.
  - **Carry-overs:** the `Diagnostics` handle in `Ctx` for V1e-1, the first pin-core producer (D216); PT-V13 notes and the VD61 orphan feed for V1d (`Report.orphans`, `absorb` merges it, `summary_orphan_note` and `absorb_merges_orphans` test the hook; no producer yet); the five V classes (`follow`, `shared`, `outside`, `unknown-value`, `frozen`) and M-G's group notes have no producer. Walk warnings are structured (D236): no carry-over.
  - **Manual check (owner-run, plan §J), follow-up open:** the `.git` path stats measured about 5.5 per directory on a synthetic tree (strace, debug build, 6051 directories, 33529 stats); M-P's plan expected about 1. Not a M-O change; investigate after the owner's real timing run (`.superpowers/sdd/2026-11-20-mo/followups.md`).
- **M-R close-out (T37; D243–D279; plan `docs/plans/m-r-remote-reads.md`; reviews `.superpowers/sdd/2026-11-21-mr/plan-review.md`, `security-review.md` (T28; fixes-first, L1–L4 fixed in M-R.T28a), `final-review.md` (T36; verdict merge; L1–L3, N1, N3–N7, N9 fixed in `M-R.T36 fix`; N2, N8 residuals); reports `mr-*-report.md`).**
  - **Closed by M-R:** P §9.10 (gate, prompt, hint, state file, `state export`/`prune`, `config show` lines and notice, typed Home-Manager options); V §15.1 row 5a; the fold over `REMOTE_READ_SWITCHES` (only `own-path-api` exists yet); the loose-project gate's core (its PT-C26 variant waits for M-G).
  - **Deviations accepted (also in the plan and commit bodies):** (1) D246: the `Terminal` travels on `Process`, not `run_tuned` (P §17). (2) D251: printable roots (no control or invisible format character; P §13.3's generator allowed newlines); origins follow M-C's `ProjectPath` charset (plan L5). (3) PT-C33 uses `own-path-api`, not `api-includes` (not built; plan O2). (4) D256: the gate annotation is also shown without `--origin` (O3). (5) D271 (empty `reads`/`hosts` invalid) and D272 (omitted `origin`) amend P §9.10 (P §9.10 "As built"). (6) D275: `--repo-remote-reads` and `--format` are checked as text, so a bad value is never echoed (K D125). (7) The gate warning is hidden at `-q`; it reaches JSON `warnings[]` only (P §10.2, J1 dev 7). (8) D255: the managed-config probe is an append-open. (9) T31 `--format` text, `gate::preview` and `Identity::new` take the extra arguments the plan did not name (J3, L0); no behaviour change. (10) T36 fixes: the export header under `--no-config` names no global file (N5); the `--all` TOML line says `your global config` (found in T36); `1 remembered answer` singular (N4).
  - **Residuals (recorded, not fixed):** security L4 (D278): the state read's dev/ino check, its post-read 1 MiB cap and its fstat owner check are untested (a race or a foreign uid only). Security N1 → V1e-1 (D274's placeholder skips deny entries: apply root-only and other deny entries against the raw canonical root without an identity). N2 `config_is_managed` by `access(W_OK)` instead of the append-open. N3 open the state file with `O_NOFOLLOW | O_NONBLOCK`. N4 property "derive `Ask` ⇒ `own_path_hosts` ≠ ∅" (or a `None` host key counts as gated) for V1e. N5 `from_os_has_no_seams` asserts `store_dir.is_none()`. N6 (T29–T32 carry-overs) is checked by T36 and done. Final review N2: the state side of D267 (`not_in_config` without `resolve_remembered`; `store`'s retain without `resolve_root`) has no test; both fail safe. Final review N8: the CI rule "the state file is not opened" for the `state` commands and the notice is confirmed by reading the code only (no seam observes an open). P12a/P12b: the state-file CI guard is in `RunGate::load` (D277) and tested through it; pin-core's own CI check is guarded by `decide_ci_never_reads_state`. Scratch folders: M-R tests remove theirs on drop (`Scratch`, `scratch_repo`, N9); the older tests keep `repo()`/`group()` (a follow-up for the `crates/pin-toolkit/.tmp` leftovers, not refactored). Plan §J items not exercised in the sandbox (owner): `home-manager switch` with an exported module; a state file owned by another uid or by root; Ctrl-C at the prompt. Home Manager `remoteReadEntry.hosts` (`nix/hm-module.nix`, `gitlabHost`) refuses IPv6 while the schema accepts it (D270; a module-side narrowing, not a fail-open). The schema's `$defs/EntryTable` is unused. `cargo deny` was not run (no dependency change). Review nits, accepted: `Scratch` is defined in the `gate.rs` and `state.rs` tests; the control-character branch of `lit()` in `tests/state_cmd.rs` is unreachable; `global` names two values in `lib.rs`.
  - **Manual check (owner-run, plan §J):** the prompt was not driven on a real terminal (no pty in the sandbox). Its text is checked by `prompt_text_golden`; the hint by `hint_golden`; the non-interactive, `-q`, `-v`, deny, export, prune, CI and `config show` texts were run with the built binary. The owner checks the prompt once on a real TTY.
  - **Carry-overs to M-G (D263):** `[repo-remote-reads]` in a group file (the error), PT-C26 trusted-group and loose-in-trusted-folder variants, PD44 (CI reads the global config only when named, `--global-config`; O5), the `# ci = true` line, PT-C24's group-file and CI-without-named-global parts, the README sentence on a loose folder below a `trusted-groups` folder.
  - **Carry-overs to V1e-1, V1e-2, V1f:** each new switch adds a row to `REMOTE_READ_SWITCHES`, `SWITCH_FIELDS`, `remoteReadSwitches` and its `hosts` function (drift tests catch a missing row); `api-includes`' H = resolve set ∩ §9.11; V1e-1: the end-to-end loose-project prompt (D268) and the identity of an origin outside `ProjectPath` (D274).

- **V1a close-out** (T23; D280–D293; plan `docs/plans/v1a-tree-origins.md`; reviews `plan-review.md`, `checkpoint-review.md`, `final-review.md` in `.superpowers/sdd/2026-11-26-v1a/`; accepted deviations in `v1a-*-report.md` and `acceptance.md`; the T22 fixes L1–L4, N1, N3 are in D282, D283, D291 and §6.3, and N2 and L5 stay open). Carry-overs:
  - the legacy `run` and `run_routes.rs` are deleted at the V1d close-out (D287); until then `run` is the test-support oracle only (BUILDS);
  - VD15 pass-wide concurrency → V1d (D286);
  - `--no-variables` (PT-C14) → V1d (D288); the M-C close-out line (§14.1) now says so;
  - `--debug` trace lines follow the plugin passes (D289); the policy trace is compared as a sorted multiset at `--concurrency 1`;
  - `yaml::tree` has no template masking (D282): V1b's helm readers must mask before they use it, or use `scan`;
  - V1d derives a group's class from its uses' `class()` and decides any disagreement (D283);
  - V1d's group rows must merge into the (line, column) order that the `Plugin::scan` contract and the stable line sort give today (§5.4 step 9, D285);
  - one physical file under two names is one entry on Unix (D291, as amended); off Unix only the canonical path shares an entry, so two hard links are two entries there (Windows is not built);
  - cross-plugin alias rows follow the pass order (D292): when the pass order differs from the route order, a plugin may see the other plugin's edits in the other order, unless neither plugin's edits change the other's targets;
  - `(dev, ino)` on an exotic filesystem (FUSE, shared-folder mounts that synthesise inode numbers): equal inodes with `nlink == 1` are no longer one file (D291, L2). Equal inodes that such a filesystem reports with `nlink > 1` on both names still merge; this residual is accepted;
  - S15 admits a row that run 1 already left `unresolved`, with the same `(file, line, reference)` (D293);
  - write timing (checkpoint L4): a pass writes nothing until all its files are planned, so a run killed midway (CI timeout, Ctrl-C) or a plugin panic leaves the current pass's files unwritten where BASE had written the earlier ones. No output change; §6.3 says "pass", not "file";
  - all routed files of a project are held in memory at once (by design for V1b);
  - `tree_parity.rs` exists twice (`pin-gitlab-ci/tests/`, `pin-helm/tests/`, 106 lines each, differing only in `MIN_FILES`/`MIN_OK`) (final review N2, left): a shared helper under pin-core `test-support` when V1b touches either; helm parity covers 3 fixtures and no masking (D282); (closed by V1b.T5, D312)
  - `Walker` is built by a struct literal in `tree()` and in `walk()` (SCAN0); extract `Walker::new` once SCAN0 is lifted;
  - the accepted residuals of §J.
  - **V1b start (follow-up, L5):** the drift snapshots (17 files, about 50 000 lines) are large: `check` and `dry-run` bodies are duplicated (about 9 400 lines), `-v` differs from the default by at most 16 diff lines per pair, and each changed file is printed in full twice. Re-record them at BASE (`159097a`) as per-file diffs (or sha256 plus changed lines), with `check` output asserted equal to `dry-run` output and one `-v` snapshot as its diff over v0. Re-record at BASE, then pass unchanged at the V1a tip. Not done in V1a: the drift corpus is frozen by D280 and DRIFT0 until then. (closed by V1b.T1, D311)

- **V1b close-out** (T28; D294–D318; plan `docs/plans/v1b-pipeline-merge.md`; reviews in `.superpowers/sdd/2026-11-26-v1b/`: `checkpoint-review.md` (T21, fixes-first: M1, M2 fixed in 027d23e, M3 in T23), `final-review.md` (T27, fixes-first: H1, M1, L1 fixed in c66beb6, dd38114, 986d130; the T26 gaps in e02a5e0; N1, N2 in a7da1e3; D318 in 461f935); `acceptance.md`; `v1b-*-report.md`). Closed by V1b: the V1a L5 and N2 carry-overs (D311, D312). The last full gate run is the T27 one (`scripts/gate.sh`, 1841 tests passed; WIRE0, SNAP0, DRIFT0, CARGO0, SCAN0, DISC0, LIB0 ok).
  - **Carry-overs to V1c** (D294, D.3): the extension points (a) `unsupported_text(tok) -> Skip`, (b) `Binding::Raw(DefId)`, (c) `ScopeCtx { frozen, display }`, (d) `Env::new(&Computed)`, (e) the row-13 tail check after `finish`; the kept signatures `Computed::get(&self, name) -> Option<Result<String, Skip>>` (owned), `Inputs` (a struct with `Default`), `Target` (an enum), `read_binding(…, ctx)`, `compose(…, env)`. V1c builds `Computed` from `ProjectEnv` (§6.5), its run-time fallback (VD60, VD72), the hash-form bindings, `rules:variables`, matrix, and rows 13–15, 21–25, 30–39, 48, 67, 85, 89, 90.
  - **Notes for V1c** (final review N3, N4): rows 37–39: `IncTarget::External(String)` keeps only the label, not the entry's scalar `Site`, so V1c adds its own include-entry reader; rows 23 and 34: `Defs::add` takes `frozen` only from `ScopeCtx`, so V1c adds a sibling function or a parameter; `workflow:rules:variables` sits below job `variables` in GitLab's precedence (`variables/_index.md`), while V §6.3 step 4 puts it above; V1c should layer the workflow names between `Globals` and the job's variables (V's rule is the safe side).
  - **Carry-overs to V1d** (D.3, plus the plan's §K R4 rule): the FS `ProjectFiles` (stable `&ProjectFile` from `&self`; `glob` = an ignore-aware listing filtered by `include_glob`; symlinks leaving the root refused), with contract tests that mirror `MemFiles`' tests; `Plugin::project` and `DynPlugin`; claiming (P-claim), occurrences (§6.7), rows; the decision whether to skip pipelines without run files; no deduplication of uses by `(at, context)` (one site can have different values in two pipelines); a walked file that no evaluated pipeline merges (budget cut-off) has no uses, so its `$` targets are unclaimed (L7, D308); a Child root's uses that read a name its trigger forwards are skipped (VD19, row 44), and the Child queue entry carries the forwarding parent's names (M4). Every whole-tree walk, including the §6.7 occurrence scan, memoises by `Rc` pointer and gets a step-budget test (§K R4).
  - **Carry-overs to V1e-1:** `ProjectFile.external` and `ProjectFiles::external`; following `project`/`component` replaces D301; the VD54 budget for followed files.
  - **Carry-over to V2:** helm readers must mask templates before `yaml::tree` (V1a, unchanged).
  - **Carry-over to V1g:** the README lists the new texts (plan L4): `document <n> of <f> is not read by GitLab`, `not a valid include entry`, `include cycle`, `more than 150 includes`, `no file matches`, `empty file`, `not a mapping`, `outside the repository`, the `extends:` and `!reference:` messages.
  - **Residuals with their target milestone:**
    - checkpoint L3 (D315 wording: any `extends` error beats any `!reference` error): fixed in the D315 row (T28).
    - checkpoint L4 (a glob with no match includes nothing in GitLab; pin is stricter): a deliberate divergence, D300 amended; accepted at V1b, the owner may veto.
    - checkpoint L5 (map-form `local:` with a variable and a glob: GitLab globs before expanding variables, pin expands first): **V1c**, when `Computed` has entries.
    - final L2 (`finish` and compose are called at two sites, `mod.rs`; `include.rs` repeats the `unsupported expansion` wording, so include paths skip `unsupported_text`): **V1c** (hook (e) at both sites; rows 31–32 through `unsupported_text`).
    - final L3 (a `$` in a `trigger: include:` path: GitLab expands it with the forwarded variables and the settings variables; pin takes it literally, so `child-$ENV.yml` becomes an Orphan with the row-47 text): **V1d**, with the forwarding; such a child then gets the row-44 "forwarded from the parent" skip.
    - final L4 (a trigger path that `normalize` rejects, or a trigger target not found, is dropped silently: no use, no entry): §J residual; **V1d**, with final L3.
    - final L5 (a trigger job's `image: $X` gets an own-scope use; GitLab rejects `image:` in trigger jobs): fixed in the D306 amended row (T28); accepted, the owner may add a policy skip.
    - checkpoint N, not named in the T28 list (no milestone given; my routing): `extend_all` skips `KEYWORDS`, so `variables: {extends: x}` is a pipeline error in GitLab and pin works on it; `extends: [.a, null]` is an error in GitLab and pin drops the null: **V1d**, with the occurrence work on the same pipelines.
    - M2 (the `hops` memo): the `extends` part is an **equivalent mutant**, not a residual. `hops` are computed fresh before the memo is read, so the caller's own check (`ancestors + hops(caller) > 11`, with `hops(caller) > hops(base)`) fails before a deeper memo hit could; a base with hops above the limit is never memoised. The reference part is killed by `reference_memo_hit_rechecks_depth` (acceptance log §4, `acceptance.md`).
    - L11 (V §15.1 row 9: S-scenarios through the binary that V1c cannot run under D295): the row-9 wording waits for the main or owner decision (a: V1c at pipeline-unit level, the S-scenarios to V1d; b: V1c wires).
  - **Accepted residuals of §J** (plan §J; owner-run or later): the GitLab ground truth (CI Lint `merged_yaml` on 2–3 real pipelines, the owner or V1d's opt-in oracle: anchors with `<<` after explicit keys, `configs/**/*.yml`, a duplicate include, `extends` at 11 and 12 hops); a leading `/` in a glob (G8: GitLab strips it, as V1b does); N4 merge-key edge cases (Psych treats `<<: *alias_to_seq` and a `<<` sequence with a non-map item as literal keys; V1b merges them); L4 item types of `!reference` lists (`[.a, [b]]` reads as its depth-1 scalars); non-header multi-document files (D317; a header with four or more documents or trailing empty documents is not re-verified); the FS `ProjectFiles` (V1d; `MemFiles` models only its contract); performance on very large configs (V1d's e2e timing run).
