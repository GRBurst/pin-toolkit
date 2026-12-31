# pin-toolkit

Pin CI references to immutable ids: container images in GitLab CI files to
digests, GitLab components and includes to commit SHAs.

`pin-toolkit` is one multi-call binary with one plugin per file format
(see [Plugins](#plugins)). It replaces the former `pin-ci` binary, which
no longer exists: `pin-ci` is now only an argv[0] alias of
`pin-toolkit gitlab-ci` (see [Aliases](#aliases)). Installation (Nix, Home
Manager, release tarballs) and the GitLab CI image are described in
[Install](#install) and [CI image](#ci-image).

## What it does

Every image or service reference is resolved to its current digest and
rewritten in place as `original-as-written@sha256:<digest>` (an existing
`@sha256:<old>` has its digest replaced; tags are never changed without
`--update`). Images on every docker-v2 registry host are pinned (see
[Multi-registry support](#multi-registry-support)). With `--update`, each
reference's tag is first bumped to the latest eligible stable tag (see
[Tag updates](#tag-updates---update)). The same run pins GitLab
**components** and **classic includes** to commit SHAs, and bumps them
with `--update` too (see [Components & includes](#components--includes)).

Edits are byte-exact and idempotent: bytes outside a reference are never
touched, and a second run reports everything `ok` and writes nothing.

## Install

Releases are on [GitHub](https://github.com/GRBurst/pin-toolkit/releases), the
release notes also in [docs/releases](docs/releases). The Cachix cache is
filled by CI on every push to `main`.

The Nix flake (`github:GRBurst/pin-toolkit`) builds for `x86_64-linux`,
`aarch64-linux` and `aarch64-darwin`. Its `default` package has every plugin
and is the store path that the Cachix cache serves. Release tarballs cover
Linux only (see [Release tarballs](#release-tarballs)).

### Nix flake input

```nix
inputs.pin-toolkit.url = "github:GRBurst/pin-toolkit";
# optional, safe: only dedups the Home Manager input of your lock
inputs.pin-toolkit.inputs.home-manager.follows = "home-manager";
```

Do **not** add `inputs.pin-toolkit.inputs.nixpkgs.follows` or
`inputs.pin-toolkit.inputs.crane.follows`. The package's store path depends
on the flake's own nixpkgs and crane, so either `follows` changes it and the
Cachix cache misses (the build then runs locally). `home-manager.follows` is
the exception: the package never uses that input.

### Nix profile and Cachix

```sh
cachix use grburst-pin-toolkit    # grburst-pin-toolkit.cachix.org
nix profile install github:GRBurst/pin-toolkit
```

Without the `cachix` CLI, add the cache to `nix.conf` (or NixOS
`nix.settings`) yourself:

```
extra-substituters = https://grburst-pin-toolkit.cachix.org
extra-trusted-public-keys = grburst-pin-toolkit.cachix.org-1:uq+dzxIgqZKNzUHyjnoqR7CnLmNRi9UpDwQb01pJJ0k=
```

### Home Manager

The minimal setup, every plugin in the build (the cached package):

```nix
# in your Home Manager modules (the flake input above)
imports = [ inputs.pin-toolkit.homeManagerModules.default ];
programs.pin-toolkit.enable = true;
```

Settings are optional. With some of them:

```nix
imports = [ inputs.pin-toolkit.homeManagerModules.default ];
programs.pin-toolkit = {
  enable = true;
  # every plugin enabled (the default): the cached package
  settings = {
    concurrency = 4;
    hosts."gitlab.example.com" = {
      kind = "gitlab";
      token-env = "GITLAB_EXAMPLE_TOKEN";   # the NAME of an environment variable
    };
  };
};
```

`settings` is written to the global config file `pin-toolkit/config.toml`
(`version = 1` is added; unset options are left out). Its options are typed
and closed — `json`, `concurrency` (1 to 256), `gitlab-host`, `walk.gitignore`,
`limits.*` (with the bounds of the [Settings reference](#settings-reference))
and `hosts."<host>"` (`kind` = `gitlab`, `helm-repo` or `oci`; `token-env`,
`username-env`, `password-env`, `ca-file`) — and any other key, such as
`pin`, `moved-tags` or `plugins` (they belong in a repository's
`.pin-toolkit.toml`), fails evaluation. The `*-env` host values are
environment-variable **names**: a value that is not a variable name of at
most 64 characters, or that starts like a token (`glpat-`, `ghp_`,
`github_pat_`, `dckr_pat_` and the other prefixes `config check` refuses),
fails evaluation, so a token with such a prefix never reaches the store; `ca-file` must
be an absolute path. The build then runs `pin-toolkit config check --global`
on the generated file, so every rule of the binary applies as well (for
example the job-scoped CI secrets a `*-env` value may not name); a
cross-built generation cannot run the binary and skips that step. The Nix
store is world-readable: never put a secret in `settings`.

`programs.pin-toolkit.plugins.<name>.enable` decides whether a plugin is
**in the build**. Disabling one makes `finalPackage` a feature-trimmed build
that is not in Cachix and compiles locally. To stop a built plugin from running
in one repository, set `[plugins.<name>] run = false` in its
`.pin-toolkit.toml`.

### Plugin override (uncached)

```nix
# a different store path: not in Cachix, compiled locally
pin-toolkit.packages.${system}.default.override { plugins = [ ]; }
```

The default is every plugin, today `gitlab-ci` and `helm`:
`override { plugins = [ "gitlab-ci" "helm" ]; }` is the same set and the cached path.
Any other set (here `[ ]`) is a different store path that Cachix does not have.

The list names the plugins to build in (`pin-toolkit plugins` shows the
built set). An unknown plugin name fails evaluation.

### Overlay

```nix
nixpkgs.overlays = [ inputs.pin-toolkit.overlays.default ];  # pkgs.pin-toolkit
```

The overlay builds with **your** nixpkgs: unless that is the same nixpkgs
revision as the flake's lock, the store path differs from the flake's package
and nothing is substituted from Cachix. The build needs rustc
>= 1.88 (let-chains in `pin-core`); nixpkgs-unstable has it.

### Release tarballs

Each `v*` release (Linux only) attaches
`pin-toolkit-v<version>-<triple>.tar.gz` and its `.sha256`, for
`x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`. The binaries are
static. Each tarball holds `pin-toolkit`, the `pin-<plugin>` and `pin-ci` aliases, `LICENSE`
and `README.md`.

```sh
sha256sum -c pin-toolkit-v<version>-x86_64-unknown-linux-musl.tar.gz.sha256
gh attestation verify pin-toolkit-v<version>-x86_64-unknown-linux-musl.tar.gz -R GRBurst/pin-toolkit
```

### macOS

There is no macOS release tarball, and the flake has no `x86_64-darwin`
output (Intel Macs: build from source). On `aarch64-darwin`, use the flake
(`nix profile install github:GRBurst/pin-toolkit`, cached once CI has pushed the
darwin build) or build from source. `cargo install` needs rustc >= 1.88 and
installs `pin-toolkit` only (no `pin-*` aliases):

```sh
cargo install --locked --git https://github.com/GRBurst/pin-toolkit pin-toolkit
```

## Usage in a repo

1. `cd` into the repository and look at the plan: `pin-toolkit --dry-run`.
   It walks the current directory (in a subfolder, only that subtree);
   `pin-toolkit --repo-root --dry-run` walks the whole repository.
2. Write the pins with `pin-toolkit`, then review them with `git diff`.
3. In CI, fail while anything would still change: `pin-toolkit --check`
   (exit `1`; see [CI image](#ci-image)).
4. Optional: a `.pin-toolkit.toml` at the project root (the git root, or the
   loose folder; see [Projects](#projects)) narrows
   or extends what is pinned (see [Configuration](#configuration)):

   ```toml
   version = 1
   [plugins.gitlab-ci]
   files = [".gitlab-ci.yml", "ci/**/*.yml"]     # replaces the default globs
   ignore = ["registry.example.com/legacy/*"]    # never touched
   image-paths = ["include.*.inputs.image"]      # see Pinning image inputs
   ```

5. When a registry login fails: `pin-toolkit --debug --dry-run` shows on
   stderr which credential source was used, never the secret (see
   [Debugging](#debugging---debug)).

Report paths are relative to the current directory. `files` globs and
`.pin-toolkit.toml` itself are relative to the project root (the project that
holds the file, see [Projects](#projects)), wherever you
run pin-toolkit; `ignore` patterns match references, not paths, so they do
not depend on where you run it either.

**Group folders.** A `.pin-toolkit.toml` in a folder above the repository
(below your home folder, outside any repository) can configure it too, but
only when that folder is listed in the global `trusted-groups`. Nothing
from such a folder applies in CI unless you opt in; see
[Group config](#group-config).

## CI image

The image `ghcr.io/grburst/pin-toolkit` runs on GitLab CI. It contains the
static `pin-toolkit` binary (all plugins), a static busybox with `sh` and
`grep`, and the CA bundle (`SSL_CERT_FILE`; for a private CA see
[TLS trust](#tls-trust)). It has **no entrypoint**, so GitLab can pipe the
job script into `sh`. Tags are `<version>` and `:latest` (not for pre-release
versions, which carry a `-`), and each index is attested. Pin the digest:

```yaml
pin-check:
  image: ghcr.io/grburst/pin-toolkit:<version>@sha256:<digest>   # from: docker buildx imagetools inspect ghcr.io/grburst/pin-toolkit:<version>
  script: [ pin-toolkit --check --json > pin-report.json ]
  artifacts: { when: always, paths: [pin-report.json] }
  rules: [ { if: $CI_PIPELINE_SOURCE == "merge_request_event" } ]
```

The image is public: pulling it needs no credentials. This repository's own
[.gitlab-ci.yml](.gitlab-ci.yml) is a working example: `dogfood` runs a
repo-wide `--check --json` with the pinned image (`.pin-toolkit.toml` keeps the
legacy sample `ci/.gitlab-ci.yml` out of that run: it is the oracle's input);
`smoke` runs the released smoke test `ci/smoke/released/smoke.sh` end to end
(pins a fixture, asserts the pins, then checks it again; it is the copy of
`ci/smoke/` from the release the image comes from, because main's copy may
already expect features that release lacks); `release-image` runs main's
`ci/smoke/smoke.sh` against the image of a `v*` tag after a
45-minute delay, because that image cannot carry a digest before GitHub has
built it. Only private registries need credentials: write them to `$HOME/.docker/config.json`
(the image sets no `HOME`, so the runner's value applies; set `HOME` in the job
if unsure), or to `config.json` in the directory an absolute `DOCKER_CONFIG`
names. [Per-host logins](#per-host-logins) lists every location and its
order; GitLab's `DOCKER_AUTH_CONFIG` variable is not read. For GitLab, the
job's `CI_JOB_TOKEN` is used for `CI_SERVER_HOST` only; set `GITLAB_TOKEN`
for the primary host (see [GitLab hosts and auth](#gitlab-hosts-and-auth)).

## Plugins

One plugin per file format, selected by subcommand or alias. This build
ships `gitlab-ci` and `helm`; `github-actions` is a known plugin id that
is not built yet (`pin-toolkit plugins` shows the state of each).

| Plugin | State | Pins |
|---|---|---|
| [gitlab-ci](#plugin-gitlab-ci) | built | images, services and OCI Helm charts in script lines to digests, components and includes to commit SHAs |
| [helm](#plugin-helm) | built | images in Helm values files (`values-image`) to digests; version ranges of chart dependencies (`chart-dependency`) to exact versions; helmfile releases (planned) |
| [github-actions](#plugin-github-actions) | known, not built | actions, docker-action, container (planned) |

## Usage

```
pin-toolkit [OPTIONS] [PATHS]...             # every enabled plugin
pin-toolkit gitlab-ci [OPTIONS] [PATHS]...   # only the gitlab-ci plugin
pin-toolkit plugins                          # compiled-in plugins, kinds, enable state
pin-toolkit config show [--origin]           # the effective configuration
```

- `PATHS` — files or directories. Default: the current directory is
  walked (a subfolder walks only that subtree). `--repo-root` walks the
  project root instead (the first ancestor of the current directory that
  contains `.git`, a directory or a file; else the current directory) and
  takes no paths:
  `pin-toolkit --repo-root a.yml` exits `2` with
  `pin-toolkit: --repo-root takes no paths (it chooses where the walk starts)`.
  Paths are shown relative to the current directory (`../.gitlab-ci.yml`);
  `files` globs match paths relative to the file's project root, and
  `.pin-toolkit.toml` is read from the project root, in both cases (every
  git repository the walk finds is its own project, see [Projects](#projects)).
  See [Which files are pinned](#which-files-are-pinned).
- A plugin subcommand must come **before** the paths:
  `pin-toolkit a.yml gitlab-ci` treats `gitlab-ci` as a path, so it is an
  all-plugins run that fails with `no plugin claims …` (exit `2`).
- clap's `help` subcommand exists (`pin-toolkit help`, `pin-toolkit help
  gitlab-ci`), so a directory named `help` must be passed as `./help`;
  `pin-toolkit help config` shows the `config` subcommand's help.
- A file named `config` in the current directory must be passed as
  `./config`: the `config` subcommand wins over a bare path.
- Options may appear before or after the subcommand.

| Option | Meaning |
|---|---|
| `--dry-run` | resolve and report without writing files |
| `--check` | `--dry-run`, and exit `1` if anything would change (CI gate) |
| `--json` | print the report as JSON (schema v1, see [Report](#report)) |
| `--no-json` | print the text report (undoes `--json`) |
| `--update` | bump versioned references to the latest compatible stable tag before pinning |
| `--no-update` | do not bump versions (undoes `--update`) |
| `--update-major` | with `--update`, also allow a higher major version |
| `--no-update-major` | do not allow a higher major version (undoes `--update-major`) |
| `--min-age-days <N>` | with `--update`, skip candidates younger than N days (`0` = off; recommended `14`) |
| `--accept-moved` | re-pin [moved tags](#moved-tags) this run even where the guard blocks them (`block` → `warn`; no env variable) |
| `-v`, `--verbose` | also print the notes on stderr (`pin-toolkit: note: …`: quiet moved tags, project and trust notes) and every site of the summary; stdout is unchanged |
| `-q`, `--quiet` | print only the error lines on stderr, and hide `ok` and `skipped` rows on stdout (totals unchanged); not with `-v` (see [Verbosity and the summary](#verbosity-and-the-summary)) |
| `--summary`, `--no-summary` | print (default) or do not print the end-of-run summary block on stderr (`summary`, `PIN_TOOLKIT_SUMMARY`) |
| `--concurrency <N>` | max resolutions in flight per plugin pass (default and bounds: [Settings reference](#settings-reference); every default: [`config show`](#config-show)) |
| `--tag-list-pages <N>` | max pages per tag list (`limits.tag-list-pages`; default and bounds: [Settings reference](#settings-reference)) |
| `--tag-list-mib <N>` | max MiB of all pages of one tag list (`limits.tag-list-mib`; default and bounds: [Settings reference](#settings-reference)) |
| `--response-mib <N>` | max MiB per response body (`limits.response-mib`; default and bounds: [Settings reference](#settings-reference)) |
| `--project-units <N>` | max work units of one project model (`limits.project-units`; default and bounds: [Settings reference](#settings-reference)). Past it the project model stops and every CI variable reference is skipped ([CI variables](#ci-variables), Limits) |
| `--only <P,…>` | run only these plugins |
| `--skip <P,…>` | do not run these plugins |
| `--pin <[SELECTOR=]STYLE>` | how references are pinned, repeatable: `--pin off` for every reference, or `--pin SELECTOR=STYLE` for the ones a selector matches (e.g. `--pin gitlab-ci:service=off`, `--pin third-party=off`); see [Pinning policy](#pinning-policy) |
| `--variables`, `--no-variables` | `--no-variables` leaves references held by CI variables unpinned: two rules `where = "variable"` and `where = "variable-part"` with `style = "off"`, shown by `config show` as `pin.rules` of the `cli` layer; `PIN_TOOLKIT_VARIABLES=false` does the same at the `env` layer. A reference whose pin lands in its own text (`image: $REG/app:1.2`) is still pinned ([CI variables](#ci-variables)) |
| `--config <FILE>` | repository config file for every project (default: each project's own `.pin-toolkit.toml` at its root); the [global config file](#global-config-file) is read separately |
| `--no-config` | read neither the repository config nor the [global config file](#global-config-file) |
| `--repo-root` | walk the project root instead of the current directory (takes no PATHS; see [Which files are pinned](#which-files-are-pinned) and [Projects](#projects)) |
| `--image-path <PATH>` | also pin the image-valued key at this dot path (gitlab-ci; repeatable; see [Pinning image inputs](#pinning-image-inputs-image-paths)) |
| `--gitignore`, `--no-gitignore` | `--no-gitignore` also walks git-ignored files (`.gitignore`, `.git/info/exclude`, git's global excludes); `[walk] gitignore = false` and `PIN_TOOLKIT_GITIGNORE=false` do the same; `.ignore` files still hide |
| `--strict-resolution`, `--no-strict-resolution` | `--no-strict-resolution` resolves the project model leniently, as GitLab does (e.g. an include glob that matches no file includes nothing instead of blocking); `strict-resolution = false` in a config file and `PIN_TOOLKIT_STRICT_RESOLUTION=false` do the same. Lenient is weaker: a variable or flag that sets it is named on stderr ([Guards, and what weakens them](#guards-and-what-weakens-them)): the guard warning (also counted in the summary and in JSON `warnings[]`), the warning for a repository file that sets it, and, for a nested project whose config weakens it, the nested-project warning |
| `--gitlab-host <H>` | primary GitLab host (default: `PIN_TOOLKIT_GITLAB_HOST`, the global file's `gitlab-host` (ignored in CI), `GITLAB_URI`, `CI_SERVER_HOST`, `gitlab.com`; see [GitLab hosts and auth](#gitlab-hosts-and-auth)) |
| `--trusted-registry <ENTRY>` | a registry prefix `host[:port][/path]` that is ours, repeatable (`trusted-registries`, env `PIN_TOOLKIT_TRUSTED_REGISTRIES`; see [Trust](#trust)) |
| `--own-path-api`, `--no-own-path-api` | ask the GitLab projects API for the project's own registry path when no offline step gives it (`own-path-api`, default off; see [Remote reads](#remote-reads)) |
| `--debug` | print debug lines on stderr: requests, retries, credential sources, never a secret (see [Debugging](#debugging---debug)) |

Bool flags come in pairs `--x`/`--no-x`; the last one wins.

`--only`/`--skip` take known plugin ids (`gitlab-ci`, `helm`,
`github-actions`); items are trimmed, empty items are dropped, and an
empty list counts as not given. An unknown id exits `2`
(``unknown plugin `x` (known: gitlab-ci, helm, github-actions)``), for
`--skip` too. `--only github-actions` in this build exits `2` with
`plugin github-actions not in this build`; `pin-toolkit --only github-actions plugins` (or
`PIN_TOOLKIT_ONLY=github-actions pin-toolkit plugins`) still lists, exit `0`, with
`pin-toolkit: warning: plugin github-actions not in this build (named by --only/PIN_TOOLKIT_ONLY; a run exits 2)`
on stderr. On the command line, `--only`/`--skip`
together with a plugin subcommand or alias exit `2`
(`--only/--skip cannot be combined with a plugin subcommand`).

Example:

```console
$ pin-toolkit --update --update-major
.gitlab-ci.yml:1  gitlab-ci:image  updated  alpine:3.20 -> alpine:3.24@sha256:25b0e91ad7048476c484f3a5128e2b5d9a4f2c1e8b7a6d5c4f3e2d1a0b9c8d7e  # alpine:3.20
.gitlab-ci.yml:4  gitlab-ci:service  updated  postgres:16 -> postgres:17@sha256:8083fbb2465d13d61f77932a49d1a1fde3c2b1a09f8e7d6c5b4a39281706f5e4  # postgres:16
pinned: 0, ok: 0, updated: 2, skipped: 0, unresolved: 0
```

### Verbosity and the summary

Two streams carry output. **stdout** is the report (rows and totals, or
`--json`); **stderr** carries notes, error lines, warnings and, with
`--debug`, debug lines. The level changes stderr and, at `quiet`, which human
rows stdout prints (`ok` and `skipped` rows are hidden). The `--json` stdout
and the exit code are the same at every level, and warnings never change the
exit code.

| Level | Set by | stdout | stderr |
|---|---|---|---|
| `quiet` | `-q`/`--quiet`, `PIN_TOOLKIT_VERBOSITY=quiet`, `verbosity = "quiet"` | rows `ok` and `skipped` not printed; totals unchanged | error lines only: no notes, no warnings, no summary |
| `default` | nothing (the default) | every row | error lines, then the summary block (or the warnings when it is off) |
| `verbose` | `-v`/`--verbose`, `PIN_TOOLKIT_VERBOSITY=verbose`, `verbosity = "verbose"` | every row | notes, error lines, the summary block with every site listed |
| `debug` | `--debug` or `PIN_TOOLKIT_DEBUG` (wins over `verbosity`, whatever its value) | as `default` | as `verbose`, plus `pin-toolkit: debug: …` lines |

- `-q` and `-v` together exit `2` (a clap usage error). `PIN_TOOLKIT_VERBOSITY`
  takes `quiet`, `default` or `verbose`; any other value (`debug` too: use
  `--debug`) exits `2` with `pin-toolkit: PIN_TOOLKIT_VERBOSITY: expected quiet,
  default or verbose`, which does not repeat the value.
- `verbosity` is a global-file, environment and command-line setting. A
  repository `.pin-toolkit.toml` that sets it is an error (exit `2`).
- Stderr order, always: debug lines (as they happen), notes, error lines,
  then the summary block, or the warnings when the summary is off. Each
  warning is printed once, even when several projects report it.
- `warning:` marks something to check (configuration, trust, moved tags);
  `note:` marks information that `-v` adds (see [Moved tags](#moved-tags)).

**The summary block** (`summary`, default `true`; levels `default` and up)
sums up what did not get pinned and why. It is printed at the end of a run
when there is something to report: a `skipped` or `unresolved` row, a
warning, or a variable pinned only in files that no pipeline here includes.
A run with only `pinned` and `ok` rows and no warning prints no summary line.
Sample block (a run with one unresolved row, one policy skip, one skip for
pinning off and one unknown `PIN_TOOLKIT_*` variable):

```console
pin-toolkit: summary: 2 skipped, 1 unresolved, 1 warning
pin-toolkit: summary: error: 1 unresolved (a lookup or internal step failed): .gitlab-ci.yml:6
pin-toolkit: summary: policy: 1 skipped (the tool's rules leave this reference alone): .gitlab-ci.yml:4
pin-toolkit: summary: off: 1 skipped (pinning off by configuration)
pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_NOPE
```

- The header counts the `skipped` and `unresolved` rows and the warnings
  (zeros are printed). Then one line per reason class that has rows, in the
  order of the table below, with its count and its fixed explanation.
- Sites are `file:line` of the rows; at `default` the first three are shown
  and the rest as `… +n more`; at `verbose` and `debug` all. `off` has no sites.
- The warnings come after the class lines, in their stderr form.
- When a variable was pinned in a file that no pipeline of the project
  includes (a template or component that other projects include), a last line
  says so, and names the lines of the pinned definitions:
  `pin-toolkit: summary: note: 1 variable pinned in files no pipeline here includes; other projects that include them are not checked: templates/go.yml:2`
  (`variables` for more than one; three sites at `default`). It is part of the
  summary block: `--no-summary` and `-q` hide it, and it is no warning and not
  in the JSON.

| Class (`reason_class` in JSON) | Printed explanation |
|---|---|
| `moved` | a pinned tag now points to another digest or commit: possible supply-chain attack; verify the move, then re-run with --accept-moved |
| `trust` | a trust guard blocked it: untrusted host or registry |
| `follow` | an include could not be read, is not followed, or needs a remote read that is off |
| `error` | a lookup or internal step failed |
| `shared` | a variable is also read elsewhere |
| `outside` | the definition is not in this run's files |
| `unknown-value` | the value is not known before run time |
| `frozen` | the definition is in a place the tool must not edit |
| `policy` | the tool's rules leave this reference alone |
| `off` | pinning off by configuration |

Turn the block off with `--no-summary`, `PIN_TOOLKIT_SUMMARY=false` or
`summary = false` (global file). Then the warnings alone are printed, after the
error lines and once. `--summary` turns it on again (the last flag wins). The
block is not printed by `config show`, `config check`, `config schema` or
`plugins`. `config show` and `plugins` filter their warnings by the level;
`config check` and `config schema` apply no configuration, so only `-q`, `-v`
and `--debug` apply to them (not the environment or the global file;
`config check` reads the global file only to tell a group file, see
[Checking a file and the schema](#checking-a-file-and-the-schema)).

### Aliases

`pin-<plugin>` (e.g. `pin-gitlab-ci`) and `pin-ci` are argv[0] aliases of
`pin-toolkit <plugin>` / `pin-toolkit gitlab-ci`: the same flags, config,
output and exit codes. The `pin-ci` alias is kept as one dispatch entry;
the Nix package and the release tarballs ship the symlinks. Elsewhere (for
example `cargo install`), create one by hand (`ln -s pin-toolkit pin-ci`). `pin-ci` has no legacy mode: without paths it
walks the current directory (there is no `ci/.gitlab-ci.yml` default any more),
and it accepts any explicit file. Usage and help texts always say
`pin-toolkit`. `pin-helm` runs the helm plugin (`pin-toolkit helm`).
`pin-github-actions` (a known plugin that is not built) exits `2` with
`plugin github-actions not in this build`.

### Which files are pinned

- **Walk start.** Without PATHS the walk starts at the current directory,
  so from `ci/` only `ci/` is walked; `--repo-root` starts at the project
  root instead. A directory passed as a path is walked the same way.
- **Gitignore.** Inside a git repository `.gitignore`, `.git/info/exclude`
  and the user's global gitignore are honoured, so results can differ per
  machine. `[walk] gitignore = false` (global or repo file),
  `PIN_TOOLKIT_GITIGNORE=false` and `--no-gitignore` walk git-ignored files
  too (the default is on: [`config show`](#config-show) prints every
  default). A `.ignore` file is always honoured, so it is the escape hatch
  that hides files whatever the gitignore setting.
- **Ignored directories.** A walk that starts inside an ignored directory
  lists its files (you asked from there); deeper ignored paths stay hidden.
- Hidden files are walked (`.gitlab-ci.yml`, `.gitlab/`); `.git` is
  skipped. Symlinks are not followed during a walk; a symlink passed
  explicitly is used as given.
- **Globs.** Each walked file is matched against the `files` globs of
  every enabled plugin, **relative to its project root** (the root of the
  innermost git repository holding it; also for an explicit directory such
  as `ci/`). gitlab-ci defaults (every default is in the block under
  [`config show`](#config-show)):
  `.gitlab-ci.yml`, `**/*.gitlab-ci.yml`, `.gitlab/ci/**/*.yml`; `*` does
  not cross `/`, and `**/*.gitlab-ci.yml` also matches
  `ci/.gitlab-ci.yml`. A file in another repository than the current one
  (a directory outside it, a nested clone, an explicit file) is matched
  relative to its own repository's root, or, in no repository, relative to
  its loose root (see [Projects](#projects)).
- **Walked files** nobody claims are ignored. A walked file claimed by two
  plugins is a per-file error (exit `2`; the other files still run):
  ``x.yml is claimed by p1 and p2 (narrow their `files` globs, or choose one: pin-toolkit <plugin> x.yml)``. `.gitlab/ci/values.yml` is one
  example: gitlab-ci and helm both claim it (see [Plugin: helm](#plugin-helm)).
- **Explicit files.** With a plugin subcommand or alias a file is claimed
  regardless of the globs. Otherwise it must match exactly one enabled
  plugin's globs (relative as above), else exit `2` before the run:
  `no plugin claims docs/readme.yml (choose one: pin-toolkit <plugin> docs/readme.yml)`.
- A file passed twice (`a.yml`, `./a.yml`, `ci/../a.yml`, or a file and its
  directory) runs once, in any argument order with the same claim. It is
  shown as its first occurrence: an explicit file as spelled, a walked
  file relative to the cwd (`./ci/` shows `ci/x.yml`). Outside a
  repository a file named with its directory is matched relative to the
  directory. Files run in path order, one after the other.
- **Walk errors** (e.g. an unreadable directory) are per-file errors:
  `pin-toolkit: secret: Permission denied (os error 13)`, exit `2`. A bad
  line in an ignore file only warns, exit unaffected:
  `pin-toolkit: warning: .gitignore:3: …`.

### Projects

A **project** is a directory that holds a `.git` entry, a directory or a
file (clones, submodules and worktrees included). Every file belongs to the
innermost project above it, and one run handles all the projects it finds,
each by its own rules:

- **Globs and config per project.** `files` globs match paths relative to
  the file's project root, and the project's own `.pin-toolkit.toml` (at its
  root) applies to its files: its `[plugins.*]`, `[pin]` and `[moved-tags]`
  settings. Run in a folder that holds several clones (`a/`, `b/`) and each
  clone is pinned by its own globs and config; the files of a clone nested
  in another (`a/vendor/c/`) are c's, not a's.
- **Loose folders.** A file in no git repository belongs to a loose
  project: the current directory when that is in no repository either and
  the file is below it, else the directory that was walked (for an explicit
  file, its own directory). The loose project's `.pin-toolkit.toml` is its
  config.
- **Explicit paths.** An explicit file is pinned with its own project's
  config, wherever you run: `pin-toolkit ../b/.gitlab-ci.yml` uses b's.
  `--repo-root` walks the current project from its root and finds the
  projects nested below it.
- **`--config`.** `--config FILE` and `PIN_TOOLKIT_CONFIG` replace every
  project's file with one; `--no-config` reads none. A run names each
  committed file they bypass, once.
- **`walk.gitignore`.** One walk finds every project, with the value of the
  project you started in (the one that holds the current directory). A
  nested project whose own config sets a different value is not walked
  again: one warning says so, e.g.
  `pin-toolkit: warning: project c: walk.gitignore = false from its config does not apply in a run started in .; run inside it`.
  Run pin-toolkit inside that project to apply its value.
- **Hiding a folder.** A `.ignore` line (always honoured) hides a nested
  clone or submodule: it is no project then. So does a `.gitignore` line
  inside a git repository, unless `walk.gitignore = false` or
  `--no-gitignore` walks ignored files. To stop one plugin in one project,
  set `[plugins.<id>] run = false` in that project's own file.
- **Config errors are per project.** A project's own `.pin-toolkit.toml`
  that cannot be read, parsed or validated skips that project only: stderr
  names the file once (`pin-toolkit: b/.pin-toolkit.toml: …`, never a
  value), the other projects run, their rows are printed and the run exits `2`
  (with no rows, the empty report is printed). In `--json` the error is listed
  under the first reported plugin's `errors` (no `line`) and the project
  appears in `projects` with a zero summary. Exception: when no plugin is
  enabled in the reported projects (the start project's plugins, or the
  run's when the start project's own config is broken, and no project with a
  routed file adds one), the error has no plugin to be listed under; then
  stderr names the file, the run stops with exit `2`, and stdout is empty,
  as for a fatal error. This holds for a nested clone or
  submodule that holds no CI file too: a vendored repository whose
  `.pin-toolkit.toml` is broken or newer than this pin-toolkit (a `version`
  other than `1`) makes the run exit `2`. To skip the folder, list it in
  `.ignore` (always honoured) or `.gitignore` (inside a git repository,
  unless `walk.gitignore = false` or `--no-gitignore`); `--skip` does not
  help, it selects plugins and the folder's config is still loaded. Errors
  in the global config file, an env value, the command line and a file named
  by `--config`/`PIN_TOOLKIT_CONFIG` stay fatal (exit `2`, stdout empty,
  nothing written).
- **Nested projects use their own guards.** A nested or vendored
  repository's files are pinned under its own `[pin]` and `[moved-tags]`
  settings, not yours. When they are weaker than the start project's, one
  warning names the project and the keys, never a value, e.g.
  `pin-toolkit: warning: project vendor/c: its config weakens pin.min-age-days compared with the start project .; its own config applies to its files`.
  The keys are `pin.update-major`, `pin.min-age-days`, the
  `pin.release-age-*` keys and `moved-tags.git-exact`, `image-exact`,
  `floating` and `accept` (see [Guards](#guards-and-what-weakens-them)); a
  project with nothing to pin is not compared, and `--config` gives every
  project the same file.
- **Nested projects' rules are judged too.** A nested project's
  `[[pin.rules]]` that give a reference weaker settings than the start
  project gives it (one of the keys above, or `style = "off"` where the
  start project pins) add one warning per rule, naming the rule by its
  index in that project's file (`pin.rules[0]` is the first `[[pin.rules]]`
  entry as written, counted from 0), the keys and the start project, never
  a value, e.g.
  `pin-toolkit: warning: project vendor/c: its pin.rules[0] weakens pin.min-age-days compared with the start project .; its own config applies to its files`.
  The comparison is made for every combination of kind, `where` and
  `whose`, with the settings each project's own defaults, file and rules
  give that combination (closest layer first), so a start-project rule that
  is narrower than the nested one, or one the nested project lacks, does
  not hide it. A start-project rule the nested project lacks shows up as
  the `its config weakens …` line, not as a line for a rule. The combinations
  include `where = "variable"` and `variable-part`, so a nested rule on
  them can warn. The start project's own rules never warn, and a project's rules are not
  compared with its own `[pin]`.
- **Who may configure a project (Unix).** A `.pin-toolkit.toml` is read only
  when you or root own it, or when you or root own the `.git` entry of its
  folder (git's `safe.directory` rule; a symlink another user made does not
  count). Otherwise it is a config error of that project (exit 2; other
  projects still run):
  `pin-toolkit: {file}: not owned by you or root (a config file outside a git repository must be; use --config to read it anyway)`,
  or, in a folder whose `.git` another user owns,
  `pin-toolkit: {file}: not owned by you or root (its folder's .git is not yours or root's; use --config to read it anyway)`.
  In a shared folder such as `/tmp` another user could plant a config that
  adds `gitlab-hosts` or weakens guards. Where this check applies, a
  `.pin-toolkit.toml` that is a symbolic link is a config error too
  (`{file}: is a symbolic link (a config file outside a git repository must not be)`,
  or `{file}: is a symbolic link (its folder's .git is not yours or root's)`),
  and at any project root one that is not a regular file (a FIFO, a folder)
  is a config error `{file}: not a regular file`. A file named with
  `--config` or `PIN_TOOLKIT_CONFIG` is never checked: you chose it, so that
  is the way to read a file someone else owns. Other platforms read the file.
- **GitLab hosts.** A project's `gitlab-hosts` enable those hosts for that
  project's files only. A host you bound in the global `[hosts]` keeps its
  token for the lookups a project's files trigger there; a repository file
  never adds a credential, and no token reaches a host that is not bound
  (see [GitLab hosts and auth](#gitlab-hosts-and-auth)).
- **Report.** With more than one project the human report adds one
  `project {root}: {summary}` line per project after the total (see
  [Report](#report)); a one-project run prints what it always did. JSON
  gains `projects`.

### Report

Human (stdout): one row per reference, the total summary line, then (when
more than one plugin ran) one summary line per plugin, then (when more than
one [project](#projects) reported) one line per project, then `follow-up:`
lines (gitlab-ci has none):

```
{file}:{line}  {plugin}:{kind}  {status}[ ({reason})]  {old} -> {new|-}  # {reference}
pinned: N, ok: N, updated: N, skipped: N, unresolved: N
{plugin}: pinned: N, ok: N, updated: N, skipped: N, unresolved: N
project {root}: pinned: N, ok: N, updated: N, skipped: N, unresolved: N
follow-up: {text}
```

Text from the repository or a server (file names, references, reasons,
follow-ups) is printed with each control character (ESC, BEL, CR, newline,
tab, C1) and each bidi or invisible format character written as its escape,
for example `\u{1b}`. A hostile CI file cannot retitle the terminal, hide
text or forge report lines. The stderr lines (per-file errors, warnings,
fatal errors) do the same; a multi-line fatal error keeps its line breaks.
The JSON report keeps the values unchanged (JSON escapes them itself).

Kinds of the gitlab-ci plugin: `image`, `service`, `component`, `include`,
`helm-oci` (see [Helm charts in scripts](#helm-charts-in-scripts-helm-oci)).
`services:` items are reported as `service` (before M5d: `image`). A
kind that is off for every reference (`--pin gitlab-ci:component=off`, or a
`[[pin.rules]]` entry, see [Pinning policy](#pinning-policy)) produces no row;
a rule that turns pinning off for only some references leaves them as
`skipped (pinning off by …)` rows. Since G1 an `include: - component:` item
gets `component` rows too; `--pin gitlab-ci:component=off` turns both forms
off (R6).

JSON (`--json`, stdout), schema version 1:

```json
{
  "schema_version": 1,
  "results": [
    { "plugin": "gitlab-ci", "kind": "image", "file": ".gitlab-ci.yml", "line": 1,
      "reference": "alpine:3.20", "old": "alpine:3.20", "new": "alpine:3.20@sha256:…",
      "status": "pinned" }
  ],
  "summary": { "pinned": 1, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0 },
  "plugins": {
    "gitlab-ci": {
      "summary": { "pinned": 1, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0 },
      "errors": [ { "file": "bad.gitlab-ci.yml", "line": 2, "message": "invalid YAML: …" } ]
    }
  },
  "follow_ups": [],
  "warnings": [],
  "projects": [
    { "root": ".", "group_files": [], "repo_file": null,
      "summary": { "pinned": 1, "ok": 0, "updated": 0, "skipped": 0, "unresolved": 0 } }
  ]
}
```

- A row has `reason` only when it has one; `new` is `null` when nothing
  would be written (`--dry-run`/`--check` rows carry `new`). An error has
  `line` only when known.
- `reason` is set on `skipped` and `unresolved` rows and, since M4b-3, on
  the `pinned`/`updated` rows of a [moved tag](#moved-tags). Every
  moved-tag reason starts with `tag moved: ` — the machine-readable
  marker (no extra JSON key). The human row hides the reason of a
  `quiet` move; JSON always keeps it.
- `plugins` has one entry per **enabled** plugin, even if it found no file
  (zero summary, no errors). The per-plugin summaries add up to `summary`.
- `errors` are sorted by file, then line, whatever their origin (read,
  parse or write error, walk error, walked file claimed twice). A walk
  error is listed under the first enabled plugin.
- `projects` lists the [projects](#projects) that had a file to pin or a
  config error, in the order of `root` (shown relative to the current
  directory). `repo_file` is the config file read (the named file with
  `--config`), `null` for none, `--no-config` or an ignored file; `summary`
  holds that project's counts; `group_files` stays empty until group config
  files exist. `projects` is always present, `[]` when nothing was found.
- A row of a CI variable (see [CI variables](#ci-variables)) has two more keys
  where they apply, both absent otherwise: `variable`, the name of the
  variable, only on the row at its definition; and `uses`, the
  `{"file", "line"}` of every line that reads it, present only when a reading
  line differs from the row's own line. The human row
  ends with `  ($TAG used at ci.yml:12, ci.yml:30)`: three sites at most, then
  `… +n more`.
- `warnings` is always present, `[]` when there is nothing to report. Each
  entry is `{"class", "file", "line", "message"}` with `file` and `line` only
  when known; `class` is `config`, `trust`, `moved` or `follow` (`other` is reserved and
  not emitted today), and `message` is the text without the `warning:`
  prefix. `message` is human-readable text, not a stable API (some texts come
  from a library): match on `class`, `file` and `line`. It lists the warnings
  of stderr (same order, each once) and never notes or the summary. Quiet and
  `--no-summary` do not change it.
- A `skipped` or `unresolved` row has `reason_class`, one of the ten classes
  of the [summary table](#verbosity-and-the-summary) (`moved`, `trust`,
  `follow`, `error`, `shared`, `outside`, `unknown-value`, `frozen`, `policy`,
  `off`). Other rows have no `reason_class`. `reason` keeps its text. These
  keys are additive, so `schema_version` stays `1`.
- The sets of `reason_class` and `warnings[].class` values are open: later
  versions may add values. An existing value is never renamed or removed
  without a bump of the report version. A consumer must treat a value it does
  not know like `other`.
- Per-file errors also go to **stderr**, in both modes:
  `pin-toolkit: {file}:{line}: {message}` or `pin-toolkit: {file}: {message}`.
- Moved-tag warnings and (with `-v`) notes go to stderr too, in both
  modes: `pin-toolkit: note: {file}:{line}: {reason}` (notes first), then the
  per-file errors, then the summary or `pin-toolkit: warning: {file}:{line}: {reason}`.
  See [Verbosity and the summary](#verbosity-and-the-summary).

### Exit codes

| Code | Meaning |
|---|---|
| `0` | nothing `unresolved` and no error; with `--check` also nothing would change |
| `1` | at least one reference `unresolved` (a [moved tag](#moved-tags) the guard blocks included); with `--check` also any row that would be `pinned` or `updated` |
| `2` | an error (below) |

Exit `2` comes in two forms:

- **Fatal, before the run:** a usage error, a config error (the global
  config file, the file named by `--config`/`PIN_TOOLKIT_CONFIG`,
  `GITLAB_URI` or `CI_SERVER_HOST`, env value,
  `--pin`, `--trusted-registry`, `--gitlab-host`), an unusable `[hosts]` `ca-file`, an explicit
  path claimed by no or two plugins, a plugin that is requested
  (subcommand, alias, `--only`, `PIN_TOOLKIT_ONLY`) but not in this build
  (`plugins` only notes the latter two). stderr says
  `pin-toolkit: {message}`; **stdout is empty, also with `--json`**;
  nothing is written.
- **Per-file:** a file that cannot be read, parsed or written, a walk
  error, a walked file claimed twice, and a [project](#projects)'s own
  `.pin-toolkit.toml` that cannot be read, parsed or validated (that
  project is skipped). The file is recorded under `plugins.<id>.errors`;
  the other files are still pinned and the report is printed.

A file that is not valid YAML (e.g. a tab as block indentation) is a
per-file error (`<path>:<line>: invalid YAML: …`); nothing in it is
changed. A tab as separator after `key:` (`image:<TAB>alpine`) is valid
YAML and is read as such. A file with bare-CR (`\r`-only) line endings is
an error too (`bare CR line endings are not supported`).

`--check` is meant as a CI gate: exit `1` when a run would change a file,
nothing is written, and `0` again after a pin run.

**Behaviour changes (M4b-2).** `--check` now verifies a pinned
component/include SHA against its version comment, so two cases that
passed before can turn it red (exit `1`):

- a one-word comment after a pinned SHA is read as its version: a stray
  `…@<sha>  # TODO` or `# pinned` becomes
  `unresolved (… not found (no tag or branch))`;
- a branch include (`ref: <sha>  # main`, as pin-toolkit writes it) is
  re-resolved on every run and is `pinned` whenever the branch has moved.

Details: [Components & includes](#components--includes).

**Behaviour changes (M4b-3).** See [Moved tags](#moved-tags) and
[Release age guard](#release-age-guard):

- a pinned component/include SHA whose exact version comment
  (`# 1.2.3`, `# v1.2.3`) now names another commit is `unresolved (tag
  moved: …)`, nothing is written, exit `1` (before: silently re-pinned),
  with `--update` too (before: bumped to the newest tag); verify it, then
  re-run with `--accept-moved`;
- a moved image is still re-pinned, but an exact tag
  (`alpine:3.20.1@sha256:…`) now has a reason in its row and a stderr
  warning; floating ones (`3.20`, no tag, branches) carry the reason in
  JSON (and as a `-v` note);
- `pinned` and `updated` rows can carry a `reason`;
- with `--update --min-age-days N`, GitLab components and includes also
  ask the Releases API (one list per project per run); a release created
  recently keeps its tag young even when the tag looks old;
- a stray one-word comment after a pinned SHA (`# TODO`) still fails,
  and the reason now says why.

**Behaviour changes (M7).** The `helm-oci` kind is on by default, so
existing repos gain targets: every `helm … oci://` script line is read.
Such a repo can see its `--check` gate turn red (exit `1`) on its first
run, and a `pin` run rewrites helm lines that need Helm ≥ 3.18 in the job
image (see [Helm charts in scripts](#helm-charts-in-scripts-helm-oci)).
To keep the old behaviour, opt out with a rule in the repository file
(`[[pin.rules]]` with `what = "gitlab-ci:helm-oci"` and `style = "off"`) or
with `--pin gitlab-ci:helm-oci=off` (see [Pinning policy](#pinning-policy)).

**Behaviour changes (M8a).** The `helm` plugin is built and on by default
(kind `values-image`), so existing repos gain targets: every walked file
named `values.yaml`, `values.yml`, `values[-.]*.yaml` or `values[-.]*.yml`
(vendored `charts/*/values.yaml` included) is read. `pin-toolkit --check`
(no subcommand) can turn red (exit `1`) on its first run, on an unpinned
image in such a file. A run without `--check` rewrites those files and
contacts their registries. A walked file that both plugins claim (for
example `.gitlab/ci/values.yml`) is a per-file error (exit `2`); named on
the command line it is fatal (exit `2`, before the run). Opt-outs:
`[plugins.helm] run = false`, `--skip helm`,
a `[[pin.rules]]` entry with `what = "helm:values-image"` and
`style = "off"` (or `--pin helm:values-image=off`), and for vendored
subcharts a narrower `files` or an `ignore` (see [Plugin: helm](#plugin-helm)). Two more
changes come with it:

- **Walked values files that do not parse.** A walked `values*.yaml` that
  is not valid YAML, or whose template spans YAML structure, is now a
  per-file error (exit `2`, nothing written in it); before, nothing read
  it. Template-only lines inside a block scalar (`config: |` followed by
  `{{- if … }}`, as in the loki, GitLab and sentry charts) are no error
  (see [Values images](#values-images-values-image)).
- **gitlab-ci: escaped image values.** A double-quoted image value with a
  `\` escape (`image: "nginx\x3a1.25"`) is now `skipped (escaped
  characters)` and never rewritten. Before, it was pinned, panicked on a
  re-pin, or was written corrupt on `--update`. An already-pinned escaped
  value is no longer verified, and `--check` stays green for it (skipped
  rows do not fail it).

**Behaviour changes (projects).** A run in a folder that holds several git
repositories now pins each repository's files by its own `files` globs and
its own `.pin-toolkit.toml`; before, the globs matched paths relative to the
folder you ran in (so `a/.gitlab/ci/x.yml` was never claimed) and the nested
configs were ignored. A nested clone or submodule inside your repository is
now its own project too: its files follow its config (its guards, its
errors), not the superproject's, and an explicit file uses its own project's
config instead of the current repository's. Compare with
`pin-toolkit --dry-run` before writing. Consequences (see
[Projects](#projects)): a nested project's weaker guards warn, and a broken
nested config exits `2` even when the clone holds no CI file (hide the
folder with `.ignore`).

A `.pin-toolkit.toml` that neither you nor root own is a config error of that
project (exit `2`, Unix) when it is outside a git repository or in a
repository whose `.git` entry neither you nor root own (a checkout another
user made); see [Projects](#projects). A broken
`.pin-toolkit.toml` of your own is no longer fatal: the run prints its
report on stdout (with `--json` the full report, the error under
`plugins.<id>.errors`) and exits `2`; before, stdout was empty. JSON gains
`projects`, and with more than one project the human report gains one
`project {root}: {summary}` line per project.

**Behaviour changes (M-C).** Pinning policy and trust arrive (see
[Pinning policy](#pinning-policy), [Trust](#trust) and
[Remote reads](#remote-reads)). Three changes can break a working setup;
the rest is additive and off or empty by default:

- **The per-kind switches are gone.** The `kinds` table under
  `[plugins.<id>]` and the `kind` flag are removed with no alias: a file with
  `kinds` exits `2` (``unknown field `kinds` ``) and the flag is an unknown
  argument (exit `2`). A kind that was `false` or `off` is now a rule that
  sets `style = "off"`, in the file or on the command line:

  ```toml
  # was: helm-oci = false in the kinds table of [plugins.gitlab-ci]
  [[pin.rules]]
  what = "gitlab-ci:helm-oci"
  style = "off"
  ```

  and `--pin gitlab-ci:helm-oci=off` for one run (was: the `kind` flag with
  the same value). The same for the other kinds (`gitlab-ci:include`,
  `helm:values-image`, …). A kind that was `true` needs only the line
  deleted: every kind is on unless a rule turns it off.
- **A nested project's weaker rules are named.** A nested or vendored
  project that sets `[[pin.rules]]` weaker than the project you started in
  (a lower `min-age-days`, a newer major allowed, `style = "off"` where the
  start project pins, and the other guard keys) now adds a warning per
  rule on stderr, on top of the existing one for its `[pin]` and
  `[moved-tags]` values. The comparison is made per kind of reference (the
  `what`, `where` and `whose` combinations), so a start-project rule that
  is narrower than the nested one does not hide it. Names only, never a
  value; exit codes and stdout are unchanged (see [Projects](#projects)).
- **The origin is read only from a `.git` you own.** The project's `origin`
  remote, which gives the own registry path and the project's own GitLab
  server, is read from `.git/config` only when the `.git` entry (and, behind
  a `.git` file, the git directory and the common directory) is owned by you
  or root; else there is no origin and one warning per project says so, in
  every run (see [Trust](#trust)). A folder outside a git repository has no
  origin.

New keys (`pin.style`, `pin.own`, `pin.rules`, `trusted-registries`,
`trust-gitlab-registry`, `own-path-api` and the `[hosts]` keys `registry`,
`remote-reads`, `remote-read-paths`) change nothing until set. A run that
sets none of them behaves as before, apart from the origin warning above
and the extra lines of `config show`.

**Behaviour changes (M-O).** Verbosity, the end-of-run summary and JSON
warnings arrive (see [Verbosity and the summary](#verbosity-and-the-summary)
and [Report](#report)). What changes for an existing setup:

- **Stderr order.** Stderr is settled once, at the end of the run: debug
  lines, notes, error lines, then the summary (or the warnings). Warnings used
  to be interleaved with the error lines of other files; now they come last.
- **The summary is on by default.** A run with a skipped or unresolved row, or
  with a warning, ends with the summary block on stderr. A script that reads
  stderr line by line can set `summary = false` or pass `--no-summary`.
- **Prefixes.** The unknown-environment-variable line and the `plugin … not in
  this build` lines are `warning:` lines (they had no prefix before). The notice that a
  plugin named by `--only` has `run = false` is a `warning:` line, printed
  only when no project ran that plugin.
- **`--debug` shows the verbose notes** (the `debug` level is above `verbose`).
  `-v` also prints one `note: project …: group none; repo …` line per
  project.
- **JSON** gains top-level `warnings` (always present) and `reason_class` on
  `skipped` and `unresolved` rows. No other key changes; `schema_version`
  stays `1`, and stdout is the same at every level.
- **New settings.** `-q`/`--quiet`, `verbosity` (`PIN_TOOLKIT_VERBOSITY` now
  takes `quiet`), `summary` (`PIN_TOOLKIT_SUMMARY`, `--summary`,
  `--no-summary`), and `PIN_TOOLKIT_DEBUG` is read once.

**Behaviour changes (M-R).** A repository's own remote-read switch now goes
through a gate (see [Remote reads a repository turns on](#remote-reads-a-repository-turns-on)).
Nothing changes for a setup that does not widen a switch in its repository
file, and the default `mode = "allow"` keeps an existing `own-path-api = true`
working as before:

- **One more `-v` line.** A repository that turns a switch on gets one note on
  stderr at `-v`, e.g. `pin-toolkit: note: project .: .pin-toolkit.toml turns
  on own-path-api for gitlab.example.com; applied (repo-remote-reads = allow)`.
  Stdout is unchanged, and so is the exit code of a run that is allowed.
- **Gate warnings at `-q`.** A warning from the gate (a denied switch, a run
  with no terminal) follows the warning rules: hidden at `-q` on stderr, and in
  the JSON `warnings[]` (class `trust`) at every level.
- **Ask modes need a terminal.** `ask` and `ask-once` are new. Where a
  repository's switch is widened and no terminal is there, the switch is not
  applied (a warning names both remedies). Under `allow`, nothing changes.
- **A repository file cannot set `[repo-remote-reads]`** (exit `2`), and invalid
  `allow` or `deny` entries in the global file exit `2`, naming the key and the
  entry's index.
- **New:** `--repo-remote-reads MODE`, `PIN_TOOLKIT_REPO_REMOTE_READS`, the
  `state` subcommands (`state export`, `state prune`), and the
  `config show` lines for the mode, the entries, the state file and the notice
  about remembered answers. JSON `schema_version` stays `1`.

**Behaviour changes (M-G).** Group configs, and the global file in CI.

1. CI no longer reads the default global config file
   (`$XDG_CONFIG_HOME/pin-toolkit/config.toml`). Name it with
   `--global-config` or `PIN_TOOLKIT_GLOBAL_CONFIG`; a `-v` note says that
   the default exists and was not read. Without a named file in CI there is
   no `[hosts]`, `trusted-groups`, `[repo-remote-reads]`, trust key, or
   verbosity, json, summary or concurrency setting from the global file.
2. Group configs: a `.pin-toolkit.toml` in a folder above a repository,
   below `$HOME`, outside any repository, listed in (or below an entry of)
   `trusted-groups`, configures that repository. Inner groups beat outer ones,
   rules included, and the repository beats the groups. An untrusted one gives
   one warning per file and run. In CI it is ignored unless
   `group-config-in-ci` is on and a global file is named (see
   [Group config](#group-config)).
3. List keys between files: the nearest file that sets `ignore`,
   `image-paths` or `trusted-registries` replaces the list (`[]` clears);
   the environment and the command line still add. A group's
   `trusted-registries` replaces the global list.
4. Refusal texts: `trusted-registries` and `trust-gitlab-registry` in a
   repository file, `[repo-remote-reads]` in any `.pin-toolkit.toml`, and a
   global-only key in a group file each get a class text (see
   [Trust](#trust)).
5. A `.pin-toolkit.toml` outside a git repository (a group file, a loose
   folder's own file, or a folder whose `.git` another user owns) that
   another user owns, that is a symbolic link, or that is not a regular file
   is a config error. It exits `2` for each project that would load it; the
   other projects run. Before, a foreign loose file was ignored with a
   warning, and a symbolic link was followed. A non-regular file at a git
   root is a config error too (no hang on a FIFO). `--config FILE` still
   reads a file someone else owns. Home Manager `home.file` links are refused:
   write group files with `home.activation` (see [Group config](#group-config)).
6. `config show`: `# ci = true` comes first in CI; `config.global-file` shows
   its origin (`default`, `cli`, `env`) and states; `config.group-files`
   lists the group files read. `--json` fills `group_files`, and a `-v` note
   names the group files.
7. `config check --global` checks `trusted-groups` entries by form only
   (absolute or `~/…`). Whether an entry lies below `$HOME` is checked when a
   run reads the file. With `HOME=/` a non-empty `trusted-groups` is a fatal
   global config error (exit `2`).
8. **Files below a listed folder.** Only files in folders you list in
   `trusted-groups` are trusted group files; every other `.pin-toolkit.toml`
   between a listed folder and a project is treated like the project's own
   file, for every project, git repositories included: its trust keys apply,
   its remote-read switches are gated by `[repo-remote-reads]` (one gate line
   or prompt names the files), a local `sources` path in it is an error, and
   the result is the same from any run folder, with nested entries too. List
   `~/projects/clientA` to trust `~/projects/clientA/.pin-toolkit.toml` for the
   repositories below it.

**Behaviour changes (V1d).** Ignore files: an in-repo `.gitignore`, `.ignore`
or `.git/info/exclude` that is a symlink, a FIFO or device, unreadable, or
larger than 1 MiB is not read. It counts as absent, and the run prints
`pin-toolkit: warning: <path>: ignore file not read (<reason>)`, with the reasons
`a symbolic link`, `not a regular file`, `larger than 1 MiB` and `not readable`.
There is no error, no exit `2`, and no skipped directory. Before, a FIFO hung
the walk, a huge or linked file was read, an unreadable file exited `2`, and a
line that was not UTF-8 exited `2`. Now every line applies, decoded leniently.
A worktree (a `.git` file) still reads `info/exclude`, through the same owner
check as the origin; a git directory owned by another user gives
`ignore file not read (gitdir not trusted)`. A `.git` symlink to a directory
is read only when its target passes that check. Git's global excludes file is
still followed when it is a link (e.g. Home Manager); a FIFO, a device or a
file over 1 MiB is refused with the warning. Git's own files are opened without
blocking and must be regular files. Normal trees do not change.

**Behaviour changes (V1e-1a).** YAML nested deeper than 256 levels:

- a CI file nested deeper than 256 levels, also through aliases, is a parse
  error: exit `2` for a run file (`<file>:<line>: invalid YAML: nesting
  deeper than 256 levels[ (through aliases)]`), `could not be read (invalid
  YAML at line <l>[, under <keys>])` for a followed include, where `<keys>`
  are the keys that enclose the line, joined by `.` (GitLab's default limit
  is 100);
- a `!reference` whose resolved value would nest deeper than 256 levels is
  skipped with `!reference resolution nests deeper than 256 levels`;
- a YAML file whose values' key paths (each value's keys and indexes from
  the root) hold more than 256 MiB, such as 1 MiB of text 100 levels deep, is
  refused: exit `2` for a run file (`<file>:<line>: too large: the key paths
  of its values exceed 256 MiB`), `could not be read (too large)` for a
  followed include. Real files hold a few kilobytes. The 256 MiB are the
  project's: its run files take their paths first, then the followed
  includes in include order. A file takes what its check walked, also the
  walks a tab after `key:` makes it repeat. A followed include refused
  after its check still takes it (all that is left when the budget
  stopped it, an invalid one also its size); once the budget is spent,
  later ones are `could not be read (too large)`.
  Run files that cross the budget only together skip the uses that read
  the file that crosses it, `include <file> cannot be followed (too large:
  the key paths of this project's files exceed 256 MiB)`.

Followed includes (`project:` and `component:`) and the three keys that
control them arrive in this version. What a run prints changes:

- **Unread project and component includes.** With `api-includes` off (the
  default), each `project:` or `component:` include of a run file is not
  read. Every variable use of its pipeline is skipped with `skipped (include
  <label> is not read (no local copy; api-includes = false))`, class `follow`,
  and there is no warning. Each such include of a run file gets one `-v` note
  (`include <label> is not read (…)`), unless a variable note already carries
  that text; nested includes get no note. With `--api-includes` the file is read through the GitLab Files API
  (see [Remote reads](#remote-reads)); a file that cannot be read gives
  `include <label> could not be read (<why>)`, one warning per include and
  text.
- **`remote:` and `template:` includes.** A pipeline whose variables are read
  and that holds one of them gets one warning per label and project, `include <label> is
  not followed in this version; variable uses of this pipeline are skipped`.
- **`follow = false`.** `plugins.<id>.follow` (`--no-follow`,
  `PIN_TOOLKIT_FOLLOW`) reads no `project:` or `component:` include, local or
  remote (`local:` includes are still read). Each such external include is `include <label> is not followed (follow = false)`, with no
  warning, also when `--api-includes` is given; its pipeline's variable uses
  are skipped.
- **A definition in a followed file.** A variable defined in a followed file
  is read only and not pinned in this version. Its row reads `$TAG is defined
  in <label>, an external include (read only)`, class `outside`. Pinning such
  a definition comes with V1e-1c.
- **An include `--update` moves.** When `--update` moves a read include to
  another version, that version is not read in the same run. The include's
  update is written; each use whose value comes from the old version's file
  is `skipped (include <label> is updated to <version>, which was not read
  in this run; run again)`, class `follow`. A read include already pinned
  to a commit whose tag moved is re-pinned the same way (with or without
  `--update`): its uses are `skipped (include <label> is re-pinned to
  <short commit>, which was not read in this run; run again)`.
- **Limits.** At most 150 included files are requested per project and plugin
  pass, in include order. Each include past that is `could not be read
  (include limit 150 reached)`, and one warning says `include limit 150 reached: <n> include(s)
  not read, first <label>`, with `at least <n>` when an included file has more
  than 151 includes: the rest are not counted. At most 50 distinct `follow` warnings are printed;
  the rest end with `<n> more follow warning(s) not shown; each skipped use
  names its include`.
- **Names in followed text.** A variable used in a followed file that nothing
  defines is named by its place, `the variable at <label>:<line> is not
  defined …`, never by its name. Run-file uses keep `$NAME`.
- **Reference chains.** A `!reference` or `extends:` chain may go 10 references
  deep. The 11th reference is skipped with `nests more than 10 levels`, as
  GitLab stops there too. An `extends:` chain past 11 levels is `extends:
  nesting too deep (more than 11 levels)`.
- **The three keys.** `plugins.<id>.follow` (default on),
  `plugins.gitlab-ci.api-includes` (default off, `--api-includes`) and
  `send-followed-text` (default off, global file, environment or flag) are in
  the [settings reference](#settings-reference); they are described in
  [Remote reads](#remote-reads).

**Behaviour changes (V1e-1b).** A `sources` URL is read in this version (see
[Project sources](#project-sources)). What a run prints changes:

- **A URL that is not valid.** A host with a trailing dot, a URL that is not
  `https`, or one with credentials, a query, a fragment or a `.git` suffix is
  a config error: exit `2`, naming the file and the key, never the URL, e.g.
  `a sources URL has an invalid host`. A global file is named relative to the
  folder the run starts in, e.g. `../xdg/pin-toolkit/config.toml`.
- **Passed-over notes.** With `-v`, an entry that is not used gets a note
  `sources entry <K> (<layer> config) is not used (<why>)`, where `<layer>` is
  `repository` or `global`, and `<why>` is `api-sources = false`, `remote
  reads to <h> are not allowed` (the host from your config, in host-key form),
  `the URL's project is outside the host's remote-read-paths`, `project moved`
  (a `3xx`: no second request). The next source is tried. The notes name the key only, never
  the URL or its path.
- **Host not enabled.** A URL host that is neither the primary host nor in the
  repository's `gitlab-hosts` gives `include <label> could not be read
  (sources entry <K> (<layer> config): host not enabled: <h>)`, with no request.
  The global file has no `gitlab-hosts` key, so a global entry also needs the
  repository to list its host. (V1e-2b changes this last sentence, see
  below.)
- **Not found.** A `404` through an entry is the generic `include <label>
  could not be read (HTTP 404; …)`, with no note naming the entry.
- **Transport errors.** Through an entry: `include <label> could not be read
  (sources entry <K> (<layer> config): <class>)`, where `<class>` is the error
  without its request URL (`: TLS: <why>` when TLS is the cause).
- **Paths that still show.** A project path can name a user, so the `sources`
  notes leave it out, but four places still show the URL's project path, and
  that is accepted: the warnings, rows, JSON and `--debug` lines of a nested include
  of a file read through a URL (e.g. `include jdoe-glpat-secret/ci-lib@v1.0:y.yml
  could not be read (HTTP 404; …)`); a transport error of a nested read in the
  same source as its parent, which is read through the URL without an entry; the
  `-v` variable notes of a name defined in a nested file of a URL-read file
  (e.g. `$SHARED_TAG is defined in jdoe-private/ci-lib@v1.0:inner.yml`); and
  the `--debug` HTTP trace, which shows the request URL of every read through a
  `sources` URL, with the project path in it.
- **A nested include can be the one not read.** When the same address is read
  through an entry from the run file and is also included from a followed file,
  a row `include <label> is not read (…)` can refer to the nested include, not
  the run file's own.
- **`config show`.** A URL is printed normalised as `https://<host>/<project>`,
  the key as written.
- **Global `api-sources = true`.** It turns on the repository's entries and
  `gitlab-hosts` without a prompt, as `api-includes` does. The hosts stay
  bounded by the global remote-reads list.

**Behaviour changes (V1e-1c).** Resolve anyway cases D and E are live.
With every `[pin.resolve-anyway]` key off, a run changes in two ways only:
the rows of *Aliases at include entries* and the tab-retry charge of *Tab retries*.
What else a run prints changes:

- **Case D (a definition in a followed file).** With `followed-definition`
  on, or a name matching its `-match`, a use of such a variable is pinned at
  its own line (`…:$TAG@sha256:<digest>  # <tag>`) when the destination is
  trusted. The definition is never written. Otherwise the use keeps its
  `$TAG is defined in <label>, an external include (read only)` row, and
  no request is sent. With D off, that row stays as before.
- **Case E (an include that is not read).** With `unseen-include` on, a use
  whose only failure is an unread external include, and whose every variable
  matches, joins its group. When every outcome is enabled, it is pinned at its
  own line from the files that were read; otherwise it keeps its `include …
  is not read (…)` row. A pin under E is checked against the text the run
  saw (the composition of the use), not against the failure. A literal use
  site pin (`image: $REG/lit:1.0@sha256:…`) carries no `# <tag>` comment. A use
  that reads no variable is pinned under `unseen-include = true` only, never
  under a name pattern. An `ignore` pattern that matches such a use hides its
  `include … is not read` row; the user's choice.
- **E rerun and D rerun.** An E rerun row carries the resolved-anyway suffix
  (`ok (resolved anyway: unseen-include; …)`); a D rerun row has none.
- **Resolved-anyway suffix.** Every resolved-anyway row, cases A–C included,
  lists at most three names in its suffix, then `… +n more`.
- **A site group without a representative.** When the lent uses of a site
  group have no representative, the group shows its own row (for instance the
  leak-guard row, `skipped (text from <label> would be sent to …; leak guard
  …)`), not the `not read` reason. The use gets one row, and no `not read` row
  is shown for it.
- **Different artifacts and other readers.** With `different-artifacts` or
  `other-readers` on, and a conflict for a name defined in a followed file
  while `followed-definition` is off, the row is `skipped ($X is defined in
  <label>, an external include (read only))`, not `unresolved`. Its exit is
  `0`, not `1`.
- **First blocking site.** A group cleared by its sites names the first
  blocking site in file order: `resolved anyway needs <file>:<line> to hold
  no definition's value`, or `resolved anyway needs every use at <file>:<line>
  to be resolved anyway`. That site may not be the root cause; the text says
  which uses must be resolved anyway as well. The status is the step-4 row's:
  a conflict stays `unresolved`.
- **Not written.** A token not written because another image on its line is
  refused says `not written: another image on this line is refused (<reason>)`.
  The refused image keeps its own row.
- **Aliases at include entries.** Every alias at an include entry (`- *e`,
  `project:`, `ref:`, `<<:`) and `component: *c` gets its own row, `skipped (no
  editable position: the value comes from an anchor or !reference)`, also in
  a default run. Before, it had no row.
- **Tab retries.** A failed YAML walk charges the bytes it parsed to the
  project's shared key-path budget (256 MiB); the tab-retry budget stays 64
  MiB per file. A run changes only at the shared budget's edge: a pipeline of
  many slow-to-parse followed files ends sooner, with `could not be read (…)`
  rows.

**New since 0.2.0:** the blocks V1e-1d, V1e-2a, M8b and V1e-2b below. "CI
variables are resolved", which stands between them, came with 0.2.0.

**Behaviour changes (V1e-1d).** The `# <tag>` comment of a pin is kept right,
and one comment can list several tags.

- **A wrong version in a comment is corrected.** A pin whose tag comes from a
  variable and whose digest is right, but whose comment names another version of the same image reads `pinned (tag
  comment 1.0 corrected to 1.1, same digest)`; `--check` exits `1` until a run
  has done it. This also overwrites a hand-written version (`# 3.19.1` beside
  `TAG: "3"` becomes `# 3`). Only versions (`1.0`, `v2`) that are tags of the
  image are corrected; words (`# approved`, `# latest`, `# reviewed, ok`)
  stay.
- A moved tag that is re-pinned gets the right version in its comment in the
  same run (before, the old one stayed).
- **Several tags on one line.** `services: [$REG/api:$A@…, $REG/worker:$B@…]
  # 2.4.1, 2.5.0` is pinned. The tags follow the order of the images whose own
  text names no literal tag (`$REG/app:$TAG`, `$IMG`; an image without any tag counts
  as `latest`). An image with its own tag, such as `$REG/busybox:1.36`, is not
  listed; equal tags stay one tag. A line that needed one comment per tag (exit
  `1`) is now re-pinned (exit `0`).
- **A literal image keeps the comment for itself.** Beside an image written
  literally (`reg.example.com/busybox:1.36`) the pins of the other images on the line are
  `skipped (no safe place for comment)`. Only `$REG/busybox:1.36` works; or put
  the literal image on its own line.
- When the number of tags does not match the images (one was removed by hand),
  the comment is a note: it is not read and not changed, and the moved-tag
  guard decides the next bump. Correct the comment by hand.
- If one image of a shared comment cannot be written late in the run (such as
  an include updated in the same run), the others wait too: `stale pin … kept:
  not written: another image on this line is refused (…)`, exit `1`.
- One tag over several images, one of which may have another (its variable is
  unknown, or it has no tag of its own): a bump beside it is refused, exit `1`,
  where it was written before: `stale pin … kept: no safe place for comment;
  write one tag per image in the comment`. Write `# 1.2.3, 1.2.3` for
  `# 1.2.3`.
- A first pin beside an image whose tag comes from another project's file is
  `skipped (no safe place for comment)` when the line has no comment. A comment
  naming another version than such a tag is corrected only with
  `followed-definition` on.
- A run whose pin in a context file has a followed variable and a right comment
  now also asks for this project's own registry path, one projects API read per
  run at most; where the path is unknown it prints `warning: own registry path
  of . unknown …`. The exit code does not change.
- No comment is written on a line that ends inside a multi-line key or tagged
  string (before, into it).
- An older pin-toolkit does not read a list and reports a bump there as a moved
  tag.
- **Memory.** Large projects use less memory. A heavy project may now reach
  `limits.project-units` earlier than before; its uses past the limit are
  skipped, and the run still exits `0`. Raise `limits.project-units` to lift it.
  Each image and include entry counts 80 units beside its texts, 2 for each part
  of its value, and 10 more for each part past the eighth.

**CI variables are resolved.** A reference held by a CI variable
(`image: $GO_IMAGE`, `image: reg.example.com/app:$TAG`, a component or an
include whose host, project or ref is a variable) used to be skipped
(`unparseable reference`, `templated reference` or `templated host`). It is
now read through the project's pipelines, looked up, and pinned where its
value is defined. Details, row
texts and limits are in [CI variables](#ci-variables); the changes are:

- **Classes.** A pin lands in one of three places, the `where` of a
  [rule](#pinning-policy): `literal` (the reference's own text), `variable`
  (a variable that holds the whole reference) and `variable-part` (a variable
  that holds part of it, such as the tag). `--no-variables` or
  `PIN_TOOLKIT_VARIABLES=false` turns the last two off.
- **The reader rule.** A variable is written only if every read of it is a
  pull of the same artifact. A variable that is also read elsewhere (a
  `script:`, a pushed tag, a reference to another image) is skipped, and one
  used for two artifacts is `unresolved`. A `variable-part` pin has a caveat:
  a variable that CI/CD settings, a group, a trigger or a dotenv report
  defines outranks the value in the YAML, and a script that reads the variable
  from the environment is invisible to the tool. See the caveat in
  [CI variables](#ci-variables).
- **Rows and JSON.** A pin lands in a definition, so its row sits at the
  definition: `variable` (the name) and `uses` (every line that reads it) are
  new keys of the JSON row, and the human row ends with
  `  ($TAG used at ci.yml:12, ci.yml:30)` (three sites, then `… +n more`).
  Rows of references that could not be resolved are `skipped` rows at their own
  line. `schema_version` stays `1`.
- **Orphan note.** A variable pinned in a file that no pipeline here includes
  adds a line to the end-of-run summary, because other projects that include
  that file are not checked.
- **Settings in effect.** `variables` (`--variables`, `--no-variables`,
  `PIN_TOOLKIT_VARIABLES`), `strict-resolution` (global and
  `plugins.gitlab-ci.strict-resolution`; `--strict-resolution`) and
  `limits.project-units` (default 19 500 000, bounds 100 000 to 100 000 000;
  about 20 B of heap per unit for usual files) now change what is pinned.
  `strict-resolution = true` (the default) blocks a pipeline whose include
  glob matches no file; a repository config that sets it to `false` prints a
  warning naming the file. There is no `--strict` flag: the setting is
  `strict-resolution`. Past `limits.project-units` the project model
  stops and every variable reference is skipped. The default fits a 2 MB
  extends-heavy configuration, as one file or as many; one file above about
  2.17 MB is refused.
- **Resolve anyway (opt-in).** A variable whose pin would change what another
  reader pulls is skipped by default. A repository turns a case on in
  [`[pin.resolve-anyway]`](#resolve-anyway): case A (one variable, several
  artifacts), case B (a script or a push also reads it), case C (its
  definition is in a file outside the run), case D (its definition is in a
  followed file) or case E (an include is not read). The pin then goes to each use
  site and keeps the variable: `image: reg/app:$TAG` becomes
  `image: reg/app:$TAG@sha256:<digest>  # 2.4.1`. The definition is never
  written, so every other reader keeps its value. The row is `pinned`, with
  `resolved_anyway` in JSON (for example `["different-artifacts"]`) and the
  human suffix `(resolved anyway: different-artifacts; $SVC_VERSION)`. A line
  with another comment already on it is refused: `skipped (no safe place for
  comment)`.
- **Recorded tag.** The trailing `# <tag>` names the tag the digest belongs
  to (several tags are listed in image order; see Behaviour changes
  (V1e-1d), which also corrects a comment naming another version). When `TAG`
  is bumped, a later run re-pins the use and replaces the comment with the new
  tag, with or without the table. It does so only when
  the recorded tag still resolves to the pinned digest. Otherwise the moved-tag
  guard decides, as for any pin. A pin it cannot rewrite gets the stale-pin
  row below.
- **Stale pins.** A held pin whose recorded tag has moved on (the variable
  now composes another tag) but that the tool cannot rewrite is never kept
  silently. Its row is `unresolved (stale pin sha256:<12 hex> kept: <reason>)`,
  with exit `1`, and `--check` exits `1` as well.
  The row also appears without `[pin.resolve-anyway]`. The reasons are
  `no safe place for comment; write one tag per image in the comment` (one
  tag over several images, one of which may have another; see Behaviour
  changes (V1e-1d)),
  `in a context file` (the use sits in a file the run reads but does not
  write, such as an included template outside the run) and
  `edit site has escapes` (a quoted token with a `\` escape). Any other
  refusal of the edit is named the same way, for example
  `no safe place for comment`. When the moved-tag guard blocks such a pin
  (`moved-tags … = "block"`), the row is the guard's own
  `unresolved (tag moved: …)`, the row the same pin gets in a run file.
- **Notes at `-v`.** Each variable that was found but not resolved gets a
  note, also with `--debug` or `verbosity = "verbose"`:
  `pin-toolkit: note: .gitlab-ci.yml:4: $APP_VERSION not resolved ($APP_VERSION
  is also used at .gitlab-ci.yml:30 (script))`. Default output does not change.
- **Components.** `component: $CI_SERVER_FQDN/…` and `$CI_SERVER_HOST/…`, as an
  include item and as a root key, are pinned at the use site, with the same
  host check and credentials as a literal host. On gitlab.com (also in a
  gitlab.com CI job) the host is not known to the tool unless
  `gitlab-hosts` lists gitlab.com, so such a component stays unpinned
  (`skipped ($CI_SERVER_FQDN cannot be computed here (GitLab host not
  configured))`). A commit-pinned include in flow style with a variable in it,
  whose version comment follows the closing `}`, is left as it is: that
  comment is not read as the recorded tag.
- **Ignore files.** An include glob lists the project with the same ignore
  rules as the walk, and the warning `ignore file not read (<reason>)` also
  comes from that listing (once per file, together with the walk's). A run
  that names its files walks no directory, so there the listing is the only
  place the file is met. A file that is tracked but ignored (`git add -f`) is
  not seen by an include glob.
- **Elsewhere.** `--concurrency` bounds each plugin pass, not each file. Off
  Unix the pass does not run and every file is pinned on its own; a note says
  so.

The global file has a `[plugins]` table, which takes only `gitlab-ci` with
`strict-resolution`, `api-includes`, `api-sources`, `check-upstream` and
`sources`; another key there is an error that names it.

**Behaviour changes (V1e-2a).** Included files of other projects are now
read from local checkouts (see [Project sources](#project-sources)).

- **No switch needed.** A `project:` or `component:` include with a literal
  address (see [Local checkouts](#local-checkouts)) is read from a local
  checkout when one qualifies: a `sources` local path (global or trusted group
  config), another repository of this run, or a checkout directly inside a
  listed `trusted-groups` folder, in that order. No request is made.
- **A default run can change.** Uses that were `skipped (include … is not read
  …)` can now resolve, so a run can write new pins and make new registry
  lookups, and `--check` can go from `0` to `1`.
- **A local clone wins over the API.** With `api-includes` on, a qualifying
  checkout is now read instead of GitLab (a `sources` URL that is used still
  wins), with what it last fetched: a branch ref reads
  `refs/remotes/origin/R`, which can lag behind both the server and your local
  branch. Only `check-upstream` (V1e-2b) checks it against the server, and
  only `-v` names the copy that was read. A `sources` URL for the project (with `api-sources`)
  still reads it from GitLab; `follow = false` (`--no-follow`) stops all
  include reads, and the uses are then skipped.
- **Read at the include's ref.** The text comes from the checkout's git objects
  (`refs/tags/R`, `refs/remotes/origin/R`, `refs/heads/R` or a full SHA; with no
  ref, `refs/remotes/origin/HEAD`), never from its working tree. `-v` names the
  copy, the ref and the commit.
- **Ownership.** The checkout's `origin` must be the included project (and, for
  an automatic one, on the include's host), and it must be yours or root's, or
  sit directly in a listed trusted folder. A foreign checkout elsewhere is not
  read (a `trust` warning). A `sources` path that fails gets a warning that
  names the entry, never the folder.
- **Passed over.** A checkout that lacks the ref, uses reftable, is SHA-256 or
  lacks an object is passed over; the reason names it (`local copy <dir> uses
  reftable; api-includes = false`) instead of `no local copy`. With `-v`, an
  unusable one also gets `local copy <dir> uses reftable; it is passed over`,
  also when GitLab then serves the include.
- **File host.** Files that a checkout's file includes are asked of the
  checkout's `origin` host, not the include's.
- **Global `sources` paths** are now read. A relative path is relative to the
  config file's folder as you name it (a linked config file's own folder, not
  the link target's).
- **Components** try both template paths (`templates/<name>.yml`, then
  `templates/<name>/template.yml`) in every local checkout before GitLab.
- **More units.** With the charge per image of V1e-1d (above), a project needs
  more units of `limits.project-units` than before. Measured: twice as many for
  a template with four images merged into 6 000 jobs, up to four times as many
  where 200 pipelines share one template. The largest such project measured, with
  long image names, went from 44 % to 91 % of the default. A project near the
  limit may now exceed it and must raise the setting.

**Behaviour changes (M8b).** Version ranges of Helm charts are pinned (see
[Chart dependencies](#chart-dependencies-chart-dependency)).

- **New default files.** The helm plugin (kind `chart-dependency`, on by
  default) now reads every `Chart.yaml` and `requirements.yaml`, vendored copies
  under `charts/` included. `--check` can go from `0` to `1` on a range, and a run
  without `--check` rewrites it. Opt-outs: `--pin helm:chart-dependency=off`, a
  `[[pin.rules]]` entry with `what = "helm:chart-dependency"` and
  `style = "off"`, or `files` of `[plugins.helm]`.
- **New requests and a new exit `1`.** A default run now asks the chart
  repository (`index.yaml` over `http` or `https`, or the OCI tag list) that a
  read `Chart.yaml` or `requirements.yaml` names for a range, vendored copies
  included. When the repository cannot be reached or needs a login you have not
  set up, the row is `unresolved` (for example `index.yaml: error sending
  request`) and the run exits `1`, also without `--check`. Without `--update`,
  exact versions ask nothing.
- **`--update` changes exact chart versions.** With `--update` (or
  `pin.update = true`), every exactly pinned dependency, vendored charts
  included, now moves to the newest version of its major, which can collide
  with Renovate. To opt out of updates alone, use a `[[pin.rules]]` entry with
  `what = "helm:chart-dependency"` and `update = false`.
- **Files that do not parse.** Such a file that is not valid YAML, or whose
  templates span YAML structure (a chart skeleton), is now a per-file error
  (exit `2`); the other files are still written. With the kind off it is not
  parsed.
- **`Chart.lock`.** After any change of a dependency, even to the version that is
  locked, `helm dependency build` fails with `out of sync` until
  `helm dependency update` ran. Review the `Chart.lock` diff: the pin is the
  highest match of the range, not the locked version.
- **Ranges in scripts.** `helm … oci://… --version ~1.2` was skipped and is now
  rewritten to the exact version and its digest. The range is not kept, so a later
  `--update` follows the major version (1.2.7 → 1.9.0), unless a rule with
  `what = "gitlab-ci:helm-oci"` has `update = false`.
- **Aliases and logins take effect.** `plugins.helm.aliases` and `[hosts]` entries
  with `kind = "helm-repo"` were only validated before; now requests use them. A
  private CA for such a host needs `SSL_CERT_FILE`.
- **`--debug`.** A challenge that repeats the login it answers is printed as
  `REDACTED`.

**Behaviour changes (V1e-2b).** A new switch asks GitLab before a local
checkout is read, and a `sources` URL of your own config works on more hosts
(see [Remote reads](#remote-reads) and [Project sources](#project-sources)).

- **New switch `check-upstream`, off by default:** `[plugins.gitlab-ci]
  check-upstream`, `PIN_TOOLKIT_CHECK_UPSTREAM`, `--check-upstream` /
  `--no-check-upstream`. Without it, this switch adds no request.
- **Branches are asked first.** With it, a file that a local checkout has at a
  branch (or at the default branch) is asked of the checkout's GitLab host
  first, and GitLab's text is used. Tags and commit ids are still read from the
  checkout, with no request.
- **The checkout is the fallback.** When GitLab gives no text, the checkout is
  read and a warning says so: `teama/ci-lib@HEAD: read from the local copy at
  <commit>; GitLab could not be asked (HTTP 503)`. Without a credential for the
  host, a 401, 403 or 404 is only a `-v` note, and so is `project moved` (a
  redirect).
- **Two fallbacks that are silent without `-v`.** The old checkout is read, and
  can pin a variable that GitLab's file reads: when GitLab answers with a
  redirect, also to a request with a token (a renamed project); and when
  `[hosts]` names a `token-env` for the host whose variable is not set in this
  shell and the request without it is refused.
- **Not allowed.** Where remote reads to the host or project are not allowed
  there is no request, and `-v` says `…; GitLab was not asked (<why>)`. For a
  nested include (one written in a followed file) there is no line at all, also
  with `-v`.
- **`api-includes` stays separate.** `check-upstream` asks only for files that
  a checkout has. A file that no checkout has is still read only with
  `api-includes`, also when GitLab's newer version of an included file asks for
  it.
- **A repository can turn it on;** `repo-remote-reads` decides, and the prompt
  has a line for it.
- **`sources` URLs.** A URL in your global config, or in a group file you trust
  (the file of a folder listed in `trusted-groups`), now works on every host
  that your global `[hosts]` allows for remote reads: the repository no longer
  has to list that host. A repository's own entries still need it.
- **Limits.** A file over 1 MiB in your checkout is not asked. Of a
  component's two possible files only the one your checkout has is asked.
- **When GitLab does not answer** (VPN off), 10 asked files take about 90
  seconds and the 150 that one project can have about 19 minutes. These are
  the least: a nested include is asked only after its parent was read, so each
  level of nesting waits again. `--no-check-upstream` skips the requests (see
  [Remote reads](#remote-reads)).

## Configuration

Settings come from these layers, each overriding the one before:
**defaults < global config file < group `.pin-toolkit.toml` files < repo
`.pin-toolkit.toml` < env `PIN_TOOLKIT_*` < CLI** (the group files are
explained in [Group config](#group-config)).
 The [global config file](#global-config-file)
(`$XDG_CONFIG_HOME/pin-toolkit/config.toml`, else
`$HOME/.config/pin-toolkit/config.toml`) is the per-user layer, shared by
all of the user's repositories (the HM module generates it).

- Scalars: the highest layer that sets them wins. For lists and tables, see
  [Merge rules](#merge-rules).
- The repo file is `--config FILE` if given, else `PIN_TOOLKIT_CONFIG`,
  else `.pin-toolkit.toml` at the project root if it exists, read for each
  [project](#projects) separately. A named file must exist (`config file
  not found: …`); a file that cannot be read exits `2` with
  `{path}: {error}`. `--no-config` reads neither the repo file nor the
  global file; `--config`/`PIN_TOOLKIT_CONFIG` replace only the repo path
  (of every project), the global file still applies. An explicit file is
  pinned with its own project's config, whichever repository that is; the
  global layer is independent of the current directory.

### `.pin-toolkit.toml`

```toml
version = 1                                   # required, must be 1
own-path-api = false                          # = --own-path-api, see Remote reads
[pin]
style = "digest"                              # "digest" | "off", see Pinning policy
update = false                                # = --update
update-major = false                          # = --update-major
min-age-days = 0                              # = --min-age-days
release-age-unknown = "allow"                 # "allow" | "block", see Release age guard
release-age-releases = true                   # ask the GitLab Releases API for dates
release-age-undated = "unknown"               # "unknown" | "commit-date": still-undated GitLab tags
own = ["registry.example.com/acme"]           # registries whose references count as own, see Trust
[[pin.rules]]                                 # settings for the references a selector matches
what = "gitlab-ci:include"                    # selectors: what, where, whose (at least one)
style = "off"                                 # the settings of [pin] (at least one)
[moved-tags]                                  # see Moved tags
git-exact = "block"                           # "block" | "warn" | "quiet"
image-exact = "warn"
floating = "quiet"
rules = [{ match = '^docker\.io/library/', action = "quiet" }]   # first match wins
[plugins.gitlab-ci]
run = true                                    # false: not run in all-plugins mode
files = [".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"]   # replaces the defaults
ignore = ["registry.example.com/legacy/*"]    # references never touched
image-paths = ["spec.inputs.image.default"]   # more image-valued keys to pin (repository or group file, see Pinning image inputs)
gitlab-hosts = ["gitlab.com", "gitlab.example.com"]   # hosts to resolve; never credentials
[walk]
gitignore = true                              # false: also walk git-ignored files (= --no-gitignore)
[plugins.helm]                                # values-image and chart-dependency; helmfile-release is not built
run = true
values = { tag-digest = true }               # false: maps without a digest key are skipped (see Plugin: helm)
aliases = { stable = "https://charts.helm.sh/stable" }   # for `repository: "@stable"`
[plugins.github-actions]                      # accepted and validated, unused until built
run = true
```

Exit `2` (the message names the file) for: a missing `version` or one
other than `1`; any unknown key or plugin id (a removed key such as `kinds`
too); a wrong type; a `[[pin.rules]]` entry with an unknown `what`, a
reserved `where`, no selector or no setting (see
[Pinning policy](#pinning-policy)); an entry of `pin.own` that is not a
registry prefix (see [Trust](#trust)); an
invalid glob in any plugin's `files`
(``invalid glob in plugins.gitlab-ci.files: …``); an invalid regex in
`moved-tags.rules` (``moved-tags.rules[0].match: invalid regex: unclosed group``); a `gitlab-hosts`
entry that is not a plain host (see [GitLab hosts and auth](#gitlab-hosts-and-auth));
a helm `aliases` URL with credentials
(`plugins.helm.aliases.<name>: a repository URL must not contain credentials`);
and the **global-only** keys `hosts`, `concurrency`, `json`, `gitlab-host`, `limits`,
`trusted-groups` and `group-config-in-ci`
(`` `hosts` is a global-only key; it is not allowed in a repository config ``).
`trusted-registries` and `trust-gitlab-registry` are refused in a repository
file too (`` `trusted-registries` is not allowed in a repository config ``);
a group file may set them.
A repository cannot set the primary GitLab host or the output format:
`gitlab-host` and `json` are global-only (exit `2`); `--dry-run`, `--check`,
`--only` and `--skip` have no file key.

`run = false` stops a plugin in all-plugins mode; `pin-toolkit <plugin>`
still runs it. A table for a known plugin that is not in this build (and
not `run = false`) prints one notice in all-plugins mode,
`pin-toolkit: warning: skipped (plugin helm not in this build)`, exit unaffected.

`ignore` patterns match a reference's key as a whole: `*` matches any run
of characters (including `/` and none), `?` one character.

- images, services, components: the value as written, quotes stripped.
  `ignore = ["alpine:3.20"]` therefore does not match an already pinned
  `alpine:3.20@sha256:…`; use `alpine:3.20*`.
- includes: `{project}@{ref}`, e.g. `gitlab-org/example@main` or
  `gitlab-org/example@*`. An include ref that cannot be rewritten (block
  or multi-line scalar) has just the ref as its key, so `g/p@*` keeps its
  `skipped (block scalar)` row.

An ignored reference has no row and is never resolved.

### Global config file

`$XDG_CONFIG_HOME/pin-toolkit/config.toml` — only when `XDG_CONFIG_HOME`
is set to a non-empty absolute path — else
`$HOME/.config/pin-toolkit/config.toml` when `HOME` is absolute (the same
on macOS). A relative value counts as unset: it would point into the
scanned repository, and this file is trusted with `[hosts]` token
bindings. If neither variable gives a directory, there is no global
layer. A missing file is simply no
layer; an unreadable or invalid one exits `2` naming the path (shown
relative to the current directory, like the repo file).

The file may set only these keys:

- `version`, `json`, `verbosity`, `summary`, `concurrency`, `gitlab-host`,
  `strict-resolution`, `trusted-registries`, `trust-gitlab-registry`,
  `own-path-api`, `send-followed-text`, `trusted-groups` and
  `group-config-in-ci`;
- the tables `[walk]`, `[limits]`, `[hosts]` and `[repo-remote-reads]`;
- in `[plugins.gitlab-ci]` only `strict-resolution`, `api-includes`,
  `api-sources`, `check-upstream` and `sources`.

It may not set `[pin]` or `[moved-tags]`, which are repository-level. An
unknown key exits `2`. For example:

```toml
version = 1              # required, must be 1

concurrency = 2          # = --concurrency
json = true              # = --json
trusted-registries = ["registry.example.com/shared"]   # = --trusted-registry, see Trust
trust-gitlab-registry = false                          # see Trust
own-path-api = false     # = --own-path-api, see Remote reads

trusted-groups = ["~/projects"]      # folders whose group files apply and whose child checkouts serve includes, see Group config
group-config-in-ci = false            # CI only with a named global file, see Group config

[walk]
gitignore = false        # = --no-gitignore

[limits]                 # resource caps, see Settings reference
tag-list-pages = 1000    # = --tag-list-pages
tag-list-mib = 64        # = --tag-list-mib
response-mib = 32        # = --response-mib
project-units = 19500000  # = --project-units

[hosts."gitlab.example.com"]  # one table per host, a plain host with optional :port
kind = "gitlab"          # "gitlab" | "helm-repo" | "oci"
token-env = "GITLAB_EXAMPLE_TOKEN"
registry = "registry.example.com:5050"   # its container registry, see Trust
remote-read-paths = ["acme/"]            # remote reads only for these projects, see Remote reads
```

Each `[hosts.<host>]` table carries exactly the keys of its kind:

- `kind = "gitlab"`: `token-env = "ENV"` — the **name** of an
  environment variable that holds the token; its value is sent as
  `PRIVATE-TOKEN` to that host (see
  [GitLab hosts and auth](#gitlab-hosts-and-auth)). Optionally
  `ca-file = "PATH"`, as for `oci`: the CA certificates of a self-hosted
  GitLab with a private CA, trusted for that host only. Three more keys
  belong to this kind alone: `registry = "host[:port]"` (the host's own
  container registry, see [Trust](#trust)), and `remote-reads = true|false`
  and `remote-read-paths = ["acme/", …]` (which requests a repository's
  files may cause to that host, see [Remote reads](#remote-reads)). On any
  other kind they exit `2`
  (``hosts."h".registry is only for kind = "gitlab"``).
- `kind = "helm-repo"`: `username-env = "ENV"` and
  `password-env = "ENV"` — the **names** of the variables that hold the
  login of a Helm repository on that host. It is sent over https only (see
  [Chart dependencies](#chart-dependencies-chart-dependency)).
- `kind = "oci"`: `ca-file = "PATH"` — an absolute path to a PEM file
  with the CA certificates of an OCI registry, trusted for that host
  only (see [TLS trust](#tls-trust)). A relative path exits `2`.

Only environment-variable **names** may appear in the file, never
secret values: the HM module generates this file into the
world-readable Nix store.

A binding grants a **credential, not a lookup**: the host still must be
the primary host or in `plugins.gitlab-ci.gitlab-hosts` to be resolved
at all. Environment tokens win over bindings — `GITLAB_TOKEN` still goes
to the primary host, `CI_JOB_TOKEN` still to `CI_SERVER_HOST` only.

Exit `2` (the message names the file) for: a missing `version` or one
other than `1`; an unknown key (including `pin`, `moved-tags` and any other
`[plugins]` key) or host kind; a key that does not belong to the table's kind;
a `*-env` value that is not a variable name of at most 64 characters,
looks like a token, or names a job-scoped CI secret (`CI_JOB_TOKEN`,
`CI_REGISTRY_PASSWORD`, `CI_DEPENDENCY_PROXY_PASSWORD`,
`CI_DEPLOY_PASSWORD`; for every kind);
and a host key that is not a plain host
(``{file}: invalid host in hosts at line L, column C (expected name[:port])``).

In CI the default global file is not read: name the file with
`--global-config` or `PIN_TOOLKIT_GLOBAL_CONFIG` (`-v` says the default
exists and was not read). `config show` prints `# ci = true` first in CI
and the `config.global-file` origin: `default`, `cli`, `env`, or
`not read in CI (PD44)`.

### Group config

A `.pin-toolkit.toml` in a folder above a repository configures every
repository below it, when the folder is listed in the global `trusted-groups`.
Such a file is a **group file**. Layers, lowest first:

```
defaults < global < group files (outermost first) < repository < env < CLI
```

A listed folder also gives [local checkouts](#local-checkouts): a checkout
directly inside it can serve `project:` and `component:` includes, whoever owns
it (in CI only with the opt-in below).

- **Which folders.** A folder is a group folder when it is strictly below
  your home folder (`$HOME`), no folder from it up to `$HOME` holds a `.git`,
  it is listed in `trusted-groups` or lies below a listed folder, and it
  holds a `.pin-toolkit.toml`. `$HOME/.pin-toolkit.toml` is never read.
  Where you start inside the repository makes no difference. With `HOME=/`
  there is no home below which a folder can lie, so a non-empty
  `trusted-groups` is a fatal global config error (exit `2`:
  `{global config path}: trusted-groups[<i>] must be a folder below $HOME`).
- **Trust.** An untrusted folder's file is skipped with one warning per run:
  `warning: {file}: group config ignored: {dir} is not in trusted-groups ({global config path})`.
  In `trusted-groups` (global file only) list folders as absolute paths or
  `~/…`, each strictly below `$HOME`. A relative entry is a form error
  (`config check --global` checks the form); whether an entry lies below
  `$HOME` is checked when a run reads the file, so a folder that is missing
  is fine.
- **Schema.** A group file has the repository schema plus the two trust keys,
  `trusted-registries` and `trust-gitlab-registry`. It may not set
  `[repo-remote-reads]` (a personal setting) or a global-only key such as
  `[hosts]`; each is refused with a class text (see [Trust](#trust)).
- **Lists.** The nearest file that sets `ignore`, `image-paths` or
  `trusted-registries` replaces the farther files' values; `[]` clears them.
  The environment and the command line still add. A repository that sets
  `ignore = []` therefore un-ignores what a group ignores:

  ```toml
  # ~/projects/.pin-toolkit.toml (group file, in trusted-groups)
  [plugins.gitlab-ci]
  ignore = ["registry.example.com/legacy/*"]

  # ~/projects/app/.pin-toolkit.toml (repository)
  [plugins.gitlab-ci]
  ignore = []                       # clears the group's list here
  ```

- **Rules and inner groups.** Each group layer has its own rank: an inner
  group beats an outer one, `[[pin.rules]]` included, and the repository
  beats every group. Settings of the repository override a group's `[pin]`.
- **Owner and symlinks.** A group file must be a regular file that you or
  root own, not a symbolic link (the owner rule of
  [Who may configure a project](#projects)). A file that fails is a config
  error of every project that would load it (exit `2` for those projects;
  the others run).
- **Trusted folders trust their files.** Every non-repository
  `.pin-toolkit.toml` below a trusted folder is read, unpacked archives
  included, and its trust keys apply: a file in an archive can add
  `trusted-registries`. Trust only folders whose contents you trust.
- **Files below a listed folder.** Only files in folders you list in
  `trusted-groups` are trusted group files; every other `.pin-toolkit.toml`
  between a listed folder and a project is treated like the project's own
  file. The rule holds for every project, git repositories included: its
  trust keys apply, its remote-read switches are gated by
  `[repo-remote-reads]` (one gate line or prompt names the files; see
  [Remote reads](#remote-reads)), and a local `sources` path in it is an error.
  The result is the same from any run folder, `x` or `x/sub` alike, and with
  nested entries: with `trusted-groups = ["~/projects", "~/projects/x/sub"]`,
  the unlisted `~/projects/x/.pin-toolkit.toml` is gated for `x`, for `x/sub`
  and for every project below them. So to trust
  `~/projects/clientA/.pin-toolkit.toml` for the repositories below it, list
  `~/projects/clientA`. A file in a listed folder itself is not gated.
- **CI.** In CI nothing here applies unless the global file is named
  (`--global-config` or `PIN_TOOLKIT_GLOBAL_CONFIG`) and the run opts in,
  with `group-config-in-ci = true` in that file, `PIN_TOOLKIT_GROUP_CONFIG_IN_CI=true`
  or `--group-config-in-ci`. Without a named file the run notes that group
  configs need one. A loose project's own `.pin-toolkit.toml` is read in CI
  as its repository file when no global file is named, or when the named one
  does not trust its folder (`trusted-groups` lists neither it nor a folder
  above it): the ordinary repository rules hold for it. When the named global
  file trusts its folder and the run does not opt in, the file is ignored,
  with the note `group config ignored in CI (it needs group-config-in-ci and
  a global config named with --global-config whose trusted-groups lists its
  folder)`; with the opt-in it is read as outside CI.

> **Warning:** enable `group-config-in-ci` only on runners whose folders above
> the checkout you control. Anyone who can write a `.pin-toolkit.toml` there
> configures your CI runs, trusted registries included.

A recipe for a CI job (the global file is only the user's own settings
for the job, `[hosts]` included):

```yaml
variables:
  PIN_TOOLKIT_GLOBAL_CONFIG: $CI_PROJECT_DIR/ci/pin-global.toml
```

A file named this way in the checkout is the fully trusted global layer
(`[hosts]` token bindings): in GitLab it is as trusted as the job script.
Prefer a protected File-type CI variable that holds the file.

**Home Manager.** `home.file` makes links into `/nix/store`, which are
refused (a symbolic link). Write a group file with `home.activation`:

```nix
home.activation.pinToolkitGroup = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
  install -m 0644 ${groupFile} "$HOME/projects/.pin-toolkit.toml"
'';
```

**Residual risks.** (1) The owner check opens the file after it canonicalises
the path; a race between the two steps is possible (the `open_canonical`
fallback, documented). (2) A `.git` planted in a group folder ends the chain
silently; the chain has no owner check on `.git` entries. (3) A `trusted-groups`
entry that is a symbolic link out of `$HOME` (`~/work -> /data/work`) is a
fatal config error.

`config show` lists the group files read for the project in
`config.group-files`, outermost first; `--origin` labels their values `group`,
and `-v` names them.

### Pinning policy

`[pin]` says how every reference of a [project](#projects) is pinned.
`[[pin.rules]]` changes that for the references a selector matches. Both
live in the project's repository file; the command line adds `--pin`. The
layers, defaults and flags of every key are in the
[Settings reference](#settings-reference).

```toml
[pin]
style = "digest"                    # "digest" (default) | "off": leave the reference as written
update = true                       # one of the six scalars, see below
own = ["registry.example.com/acme"] # registries that count as own, see Trust

[[pin.rules]]                       # a selector (what, where, whose) and the settings it changes
whose = "third-party"
update = false                      # bump versions of our own references only

[[pin.rules]]
what = "gitlab-ci:include"
style = "off"                       # never touch project includes
```

- **Settings.** `style` and six scalars: `update`, `update-major`,
  `min-age-days`, `release-age-unknown`, `release-age-releases` and
  `release-age-undated` (see [Interactions](#interactions) and
  [Release age guard](#release-age-guard)). `[pin]` sets them for every
  reference; a rule sets any of them for the references it selects and
  leaves the others alone. `own` and `rules` are not settings a rule can
  set.
- **Selectors.** A rule has at least one of `what`, `where` and `whose` and
  sets at least one setting (else exit `2`: ``pin.rules[0] has no selector;
  settings for every reference go in [pin]`` or ``pin.rules[0] sets
  nothing``). A reference matches when it matches every selector the rule
  has:
  - `what` is a plugin (`gitlab-ci`, `helm`) or one of its kinds
    (`gitlab-ci:include`). The kinds are `image`, `service`, `component`,
    `include` and `helm-oci` of gitlab-ci, `values-image` and
    `chart-dependency` of helm
    (`pin-toolkit plugins` lists them; the planned kinds of a plugin are
    accepted too); an unknown plugin or kind exits `2`.
  - `where` is where the pin of the reference lands: `literal` (the
    reference's own text; every reference without a CI variable), `variable`
    (a CI variable that holds the whole reference) or `variable-part` (a CI
    variable that holds part of it, such as the tag), see
    [CI variables](#ci-variables). `input-default` and `recipe` are reserved
    (exit `2`).
  - `whose` is `own` or `third-party`: whether the reference's registry (or,
    for a component or include, its GitLab project) is own, see
    [Trust](#trust). Everything that is not own is third-party.
- **Which rule wins.** Every matching rule applies, the weakest first, and
  for each setting the last rule that sets it wins. The order is: the
  layer, closest to the command line last (repository file, then
  environment, then command line); within a layer the rule with more
  selectors; then a `what` that names a kind over one that names only a
  plugin; then the later one in the file (or among the `--pin` flags). The
  value a layer gives without a selector (a `[pin]` key, a variable such as
  `PIN_TOOLKIT_UPDATE`, a flag such as `--update`) counts as a rule with no
  selector in that layer. So a layer beats every rule of the layers before
  it, and inside a layer a rule with selectors beats the layer's own
  selector-less values.

  Worked example. The repository file has `[pin] style = "digest"` and a
  rule `whose = "third-party"`, `style = "off"`: third-party references
  are skipped and our own are pinned, because the rule has a selector and
  `[pin]` has none, in the same layer. `--pin third-party=digest` on top
  of that file pins third-party references again: the command line is
  closer than the file, whatever the selectors. Likewise a rule
  `whose = "own"`, `update = false` in the file does not stop `--update`
  from updating our own references.
- **Rows and labels.** A kind that is off for every reference (`[pin]
  style = "off"`, `--pin off`, or a rule such as `what =
  "gitlab-ci:include"`, `style = "off"` that no other rule undoes) is not
  scanned: it has no rows, like a disabled kind. For the references an off
  rule leaves out only (a `whose` or `where` rule) the row is `skipped`
  and names the rule, also for a reference that is already pinned; a
  skipped row never fails `--check`:

  ```console
  $ pin-toolkit --dry-run
  .gitlab-ci.yml:1  gitlab-ci:image  skipped (pinning off by pin.rules[0] in repo)  alpine:3.20 -> -  # alpine:3.20
  ```

  The label is that of the last rule that set the style: `pin.rules[i] in
  repo`, `pin in repo` (the `[pin] style` of the file), `--pin {value}` as
  you typed it, or `defaults`. `i` counts the `[[pin.rules]]` entries of
  that file as written, from 0, the same `i` as in an error such as
  `pin.rules[0] sets nothing`, whatever order the rules apply in.
- **`--pin`.** `--pin STYLE` sets `pin.style` for this run
  (`--pin off`). `--pin SELECTOR=STYLE` adds a rule that sets the style for
  the references the selector matches. A selector is one to three tokens
  joined by `+`, at most one for each of `what`, `where` and `whose`, told
  apart by their value: `--pin third-party+gitlab-ci:image=off`. It can be
  given more than once. `--pin` sets the style only; the scalars have their
  own flags (`--update`, `--min-age-days`, …). A bad value exits `2` with
  the fixed text `pin-toolkit: --pin expects [SELECTOR=]STYLE (tokens …)`
  and never prints the value.
- **`config show`.** It prints `pin.style`, the six scalars, `pin.own` and
  `pin.rules`. `pin.rules` is one line, a TOML inline array with the rules
  in the order above (the weakest first, not file order) and the keys of
  each in the order `what`, `where`, `whose`, then the settings. With
  `--origin` the comment lists the origin of every element: the layer and,
  for a rule of the file, its `pin.rules[i]` as in rows and errors, so the
  line maps back to the file. For the file above and
  `--pin third-party=digest`:

  ```console
  $ pin-toolkit config show --origin --pin third-party=digest
  …
  pin.rules = [{ whose = "third-party", style = "off" }, { whose = "third-party", style = "digest" }]  # repo pin.rules[0], cli
  …
  ```
- **Nested projects.** A nested project's rules that are weaker than the
  start project's are named on stderr, see [Projects](#projects).

### `config show`

`pin-toolkit config show` prints the effective configuration of the current
directory's [project](#projects) without walking the repository: the two
config-file paths (`config.global-file` with its origin, `config.group-files`,
`config.repo-file`; `none` when there is no file; a repo file the owner rule
refuses is named by the same error a run prints; in CI the first line is
`# ci = true`), the
scalar settings, every plugin's settings (defaults included for
compiled-in plugins; only set keys for plugins not in this build) and
the `[hosts]` bindings. It prints environment-variable *names* from
`[hosts]`, never their values.

`--origin` appends the layer each value comes from — `default`,
`global`, `group` (any number of group files is one `group`), `repo`, `env`
or `cli`. For a list that the nearest file replaces (`ignore`,
`image-paths`, `trusted-registries`) it names that file's layer and the
environment or command-line layers that add to it, joined by `+` (for
example `repo+cli`). `gitlab-host` shows `# env` when the primary host
comes from `GITLAB_URI` or `CI_SERVER_HOST`. Invalid
`CI_SERVER_HOST`/`GITLAB_URI` values still exit `2`, and
`--only`/`--skip` cannot be combined with `config show` (exit `2`).

```console
$ pin-toolkit config show --origin
# config.global-file = ".config/pin-toolkit/config.toml"  # default
# config.repo-file = ".pin-toolkit.toml"  # repo
pin.style = "digest"  # default
pin.update = true  # repo
pin.update-major = false  # default
pin.min-age-days = 0  # repo
pin.release-age-unknown = "allow"  # default
pin.release-age-releases = true  # default
pin.release-age-undated = "commit-date"  # repo
pin.own = ["registry.example.com/acme"]  # repo
pin.rules = [{ whose = "third-party", update = false }, { what = "gitlab-ci:include", style = "off" }]  # repo pin.rules[0], repo pin.rules[1]
moved-tags.git-exact = "block"  # default
moved-tags.image-exact = "warn"  # repo
moved-tags.floating = "quiet"  # default
moved-tags.rules = [{ action = "quiet", match = '^docker\.io/library/' }]  # repo
concurrency = 2  # global
walk.gitignore = true  # repo
json = true  # global
trusted-registries = ["registry.example.com/shared"]  # global
limits.tag-list-pages = 1000  # global
limits.tag-list-mib = 64  # default
gitlab-host = "gitlab.com"  # default
plugins.gitlab-ci.ignore = ["registry.example.com/legacy/*"]  # repo
plugins.gitlab-ci.gitlab-hosts = ["gitlab.example.com"]  # repo
hosts."gitlab.example.com".kind = "gitlab"  # global
hosts."gitlab.example.com".token-env = "GITLAB_EXAMPLE_TOKEN"  # global
hosts."registry.example.com".kind = "oci"  # global
hosts."registry.example.com".ca-file = "/etc/ssl/certs/corp-ca.pem"  # global
```

(An excerpt: the defaults of the other keys are omitted. Without `--origin`
the `  # …` suffixes are omitted; the `# …` meta lines (`config.*`, `moved-tags.accept`) stay comments.
Paths are shown relative to the current directory — in this example
`$HOME` is the repository root itself.)

With no configuration file and no environment, `config show` prints every default:

<!-- defaults:begin -->
```toml
# config.global-file = "none"
# config.group-files = []
# config.repo-file = "none"
# state.remote-reads-file = "none"
pin.style = "digest"
pin.update = false
pin.update-major = false
pin.min-age-days = 0
pin.release-age-unknown = "allow"
pin.release-age-releases = true
pin.release-age-undated = "unknown"
pin.own = []
pin.rules = []
pin.resolve-anyway.different-artifacts = false
pin.resolve-anyway.different-artifacts-match = ""
pin.resolve-anyway.other-readers = false
pin.resolve-anyway.other-readers-match = ""
pin.resolve-anyway.outside-run = false
pin.resolve-anyway.outside-run-match = ""
pin.resolve-anyway.followed-definition = false
pin.resolve-anyway.followed-definition-match = ""
pin.resolve-anyway.unseen-include = false
pin.resolve-anyway.unseen-include-match = ""
moved-tags.git-exact = "block"
moved-tags.image-exact = "warn"
moved-tags.floating = "quiet"
moved-tags.rules = []
# moved-tags.accept = false
concurrency = 4
walk.gitignore = true
strict-resolution = true
json = false
verbosity = "default"
summary = true
trusted-groups = []
group-config-in-ci = false
trusted-registries = []
trust-gitlab-registry = false
own-path-api = false
send-followed-text = false
repo-remote-reads.mode = "allow"
repo-remote-reads.allow = []
repo-remote-reads.deny = []
limits.tag-list-pages = 1000
limits.tag-list-mib = 64
limits.response-mib = 32
limits.project-units = 19500000
limits.http-timeout-secs = 30
limits.helper-timeout-secs = 30
limits.retry-attempts = 4
limits.retry-base-ms = 1000
limits.retry-cap-ms = 8000
limits.retry-budget-secs = 60
limits.retry-after-max-secs = 30
gitlab-host = "gitlab.com"
# remote-read-hosts = []
plugins.gitlab-ci.run = true
plugins.gitlab-ci.files = [".gitlab-ci.yml", "**/*.gitlab-ci.yml", ".gitlab/ci/**/*.yml"]
plugins.gitlab-ci.ignore = []
plugins.gitlab-ci.image-paths = []
plugins.gitlab-ci.gitlab-hosts = []
plugins.gitlab-ci.follow = true
plugins.gitlab-ci.api-includes = false
plugins.gitlab-ci.api-sources = false
plugins.gitlab-ci.check-upstream = false
plugins.helm.run = true
plugins.helm.files = ["**/Chart.yaml", "**/requirements.yaml", "**/values.yaml", "**/values.yml", "**/values[-.]*.yaml", "**/values[-.]*.yml"]
plugins.helm.ignore = []
plugins.helm.values.tag-digest = true
```
<!-- defaults:end -->

### Settings reference

Every key, its values, default, the layers that may set it, its environment
variable and flags, its merge rule and its security class (C credential
binding, T trust, L leak-capable, P supply-chain guard, R resource cap).
Generated from `pin_core::keys::KEYS`; `crates/pin-toolkit/tests/readme_keys.rs`
fails when this table and the registry differ. Layers: G global file,
F group file, R repo file, E environment, C command line. Merge `nearest`:
the nearest file that sets the list replaces it (`[]` clears); environment
and command line add.

<!-- keys:begin -->
| Key | Values | Default | Layers | Env | Flags | Merge | Class |
|---|---|---|---|---|---|---|---|
| `json` | bool | false | G E C | `PIN_TOOLKIT_JSON` | `--json`, `--no-json` | last | - |
| `concurrency` | 1..=256 | 4 | G E C | `PIN_TOOLKIT_CONCURRENCY` | `--concurrency` | last | R |
| `gitlab-host` | host | `gitlab.com` | G E C | `PIN_TOOLKIT_GITLAB_HOST` | `--gitlab-host` | last | C |
| `walk.gitignore` | bool | true | G F R E C | `PIN_TOOLKIT_GITIGNORE` | `--gitignore`, `--no-gitignore` | last | - |
| `strict-resolution` | bool | true | G F R E C | `PIN_TOOLKIT_STRICT_RESOLUTION` | `--strict-resolution`, `--no-strict-resolution` | last | P |
| `limits.tag-list-pages` | 1..=100000 | 1000 | G E C | `PIN_TOOLKIT_TAG_LIST_PAGES` | `--tag-list-pages` | last | R |
| `limits.tag-list-mib` | 1..=4096 | 64 | G E C | `PIN_TOOLKIT_TAG_LIST_MIB` | `--tag-list-mib` | last | R |
| `limits.response-mib` | 1..=4096 | 32 | G E C | `PIN_TOOLKIT_RESPONSE_MIB` | `--response-mib` | last | R |
| `limits.project-units` | 100000..=100000000 | 19500000 | G E C | `PIN_TOOLKIT_PROJECT_UNITS` | `--project-units` | last | R |
| `limits.http-timeout-secs` | 1..=3600 | 30 | G E | `PIN_TOOLKIT_HTTP_TIMEOUT_SECS` | — | last | R |
| `limits.helper-timeout-secs` | 1..=600 | 30 | G E | `PIN_TOOLKIT_HELPER_TIMEOUT_SECS` | — | last | R |
| `limits.retry-attempts` | 1..=10 | 4 | G E | `PIN_TOOLKIT_RETRY_ATTEMPTS` | — | last | R |
| `limits.retry-base-ms` | 1..=60000 | 1000 | G E | `PIN_TOOLKIT_RETRY_BASE_MS` | — | last | R |
| `limits.retry-cap-ms` | 1..=600000 | 8000 | G E | `PIN_TOOLKIT_RETRY_CAP_MS` | — | last | R |
| `limits.retry-budget-secs` | 0..=3600 | 60 | G E | `PIN_TOOLKIT_RETRY_BUDGET_SECS` | — | last | R |
| `limits.retry-after-max-secs` | 0..=3600 | 30 | G E | `PIN_TOOLKIT_RETRY_AFTER_MAX_SECS` | — | last | R |
| `hosts.<host>.kind` | gitlab\|helm-repo\|oci | — | G | — | — | replace | C |
| `hosts.<host>.token-env` | env name | — | G | — | — | replace | C |
| `hosts.<host>.username-env` | env name | — | G | — | — | replace | C |
| `hosts.<host>.password-env` | env name | — | G | — | — | replace | C |
| `hosts.<host>.ca-file` | absolute path | — | G | — | — | replace | T |
| `hosts.<host>.registry` | registry host | — | G | — | — | replace | T |
| `hosts.<host>.remote-reads` | bool | primary: true; others and shared SaaS: false | G | — | — | replace | L |
| `hosts.<host>.remote-read-paths` | strings | — | G | — | — | replace | L |
| `trusted-groups` | strings | [] | G | — | — | replace | T |
| `group-config-in-ci` | bool | false | G E C | `PIN_TOOLKIT_GROUP_CONFIG_IN_CI` | `--group-config-in-ci`, `--no-group-config-in-ci` | last | T |
| `trusted-registries` | strings | [] | G F E C | `PIN_TOOLKIT_TRUSTED_REGISTRIES` | `--trusted-registry` | nearest | T |
| `trust-gitlab-registry` | bool | false | G F E | `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY` | — | last | T |
| `own-path-api` | bool | false | G F R E C | `PIN_TOOLKIT_OWN_PATH_API` | `--own-path-api`, `--no-own-path-api` | last | L |
| `plugins.gitlab-ci.api-includes` | bool | false | G F R E C | `PIN_TOOLKIT_API_INCLUDES` | `--api-includes`, `--no-api-includes` | last | L |
| `plugins.gitlab-ci.api-sources` | bool | false | G F R E C | `PIN_TOOLKIT_API_SOURCES` | `--api-sources`, `--no-api-sources` | last | L |
| `plugins.gitlab-ci.check-upstream` | bool | false | G F R E C | `PIN_TOOLKIT_CHECK_UPSTREAM` | `--check-upstream`, `--no-check-upstream` | last | L |
| `plugins.gitlab-ci.sources.<project>` | URL | — | G F R | — | — | replace | L |
| `send-followed-text` | bool | false | G E C | `PIN_TOOLKIT_SEND_FOLLOWED_TEXT` | `--send-followed-text`, `--no-send-followed-text` | last | L |
| `repo-remote-reads.mode` | allow\|ask\|ask-once\|deny | `allow` | G E C | `PIN_TOOLKIT_REPO_REMOTE_READS` | `--repo-remote-reads` | last | T |
| `repo-remote-reads.allow` | entries | [] | G | — | — | — | T |
| `repo-remote-reads.deny` | entries | [] | G | — | — | — | T |
| `state.remote-reads-file` | path | $XDG_STATE_HOME/pin-toolkit/remote-reads.toml | — | — | — | — | T |
| `pin.style` | digest\|off | `digest` | F R C | — | — | last | - |
| `pin.update` | bool | false | F R E C | `PIN_TOOLKIT_UPDATE` | `--update`, `--no-update` | last | - |
| `pin.update-major` | bool | false | F R E C | `PIN_TOOLKIT_UPDATE_MAJOR` | `--update-major`, `--no-update-major` | last | - |
| `pin.min-age-days` | 0..=4294967295 | 0 | F R E C | `PIN_TOOLKIT_MIN_AGE_DAYS` | `--min-age-days` | last | P |
| `pin.release-age-unknown` | allow\|block | `allow` | F R E | `PIN_TOOLKIT_RELEASE_AGE_UNKNOWN` | — | last | P |
| `pin.release-age-releases` | bool | true | F R E | `PIN_TOOLKIT_RELEASE_AGE_RELEASES` | — | last | L |
| `pin.release-age-undated` | unknown\|commit-date | `unknown` | F R E | `PIN_TOOLKIT_RELEASE_AGE_UNDATED` | — | last | P |
| `pin.own` | strings | [] | F R | — | — | replace | T |
| `pin.rules` | rules | [] | F R C | — | `--pin` | concat | - |
| `pin.resolve-anyway.different-artifacts` | bool | false | F R | — | — | last | - |
| `pin.resolve-anyway.different-artifacts-match` | regex | `` | F R | — | — | last | - |
| `pin.resolve-anyway.other-readers` | bool | false | F R | — | — | last | - |
| `pin.resolve-anyway.other-readers-match` | regex | `` | F R | — | — | last | - |
| `pin.resolve-anyway.outside-run` | bool | false | F R | — | — | last | - |
| `pin.resolve-anyway.outside-run-match` | regex | `` | F R | — | — | last | - |
| `pin.resolve-anyway.followed-definition` | bool | false | F R | — | — | last | - |
| `pin.resolve-anyway.followed-definition-match` | regex | `` | F R | — | — | last | - |
| `pin.resolve-anyway.unseen-include` | bool | false | F R | — | — | last | - |
| `pin.resolve-anyway.unseen-include-match` | regex | `` | F R | — | — | last | - |
| `moved-tags.git-exact` | block\|warn\|quiet | `block` | F R E | `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT` | — | last | P |
| `moved-tags.image-exact` | block\|warn\|quiet | `warn` | F R E | `PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT` | — | last | P |
| `moved-tags.floating` | block\|warn\|quiet | `quiet` | F R E | `PIN_TOOLKIT_MOVED_TAGS_FLOATING` | — | last | P |
| `moved-tags.rules` | rules | [] | F R | — | — | replace | P |
| `plugins.<id>.run` | bool | per plugin | F R | — | — | last | - |
| `plugins.<id>.follow` | bool | true | F R E C | `PIN_TOOLKIT_FOLLOW` | `--follow`, `--no-follow` | last | L |
| `plugins.<id>.files` | globs | per plugin | F R | — | — | replace | - |
| `plugins.<id>.ignore` | globs | [] | F R | — | — | nearest | - |
| `plugins.gitlab-ci.gitlab-hosts` | hosts | [] | F R | — | — | replace | L |
| `plugins.gitlab-ci.image-paths` | strings | [] | F R C | — | `--image-path` | nearest+dedup | - |
| `plugins.gitlab-ci.strict-resolution` | bool | strict-resolution | G F R | — | — | last | - |
| `plugins.helm.aliases.<name>` | URL | — | F R | — | — | replace | L |
| `plugins.helm.values.tag-digest` | bool | true | F R | — | — | last | - |
| `version` | const 1 | 1 | G F R | — | — | — | - |
| `moved-tags.accept` | bool | false | C | — | `--accept-moved` | last | P |
| `verbosity` | quiet\|default\|verbose | `default` | G E C | `PIN_TOOLKIT_VERBOSITY` | `--verbose`, `--quiet` | last | - |
| `summary` | bool | true | G E C | `PIN_TOOLKIT_SUMMARY` | `--summary`, `--no-summary` | last | - |
| `debug` | bool | false | E C | `PIN_TOOLKIT_DEBUG` | `--debug` | last | L |
| `variables` | bool | true | E C | `PIN_TOOLKIT_VARIABLES` | `--variables`, `--no-variables` | last | - |
| `config.repo-file` | path | .pin-toolkit.toml at each project root | E C | `PIN_TOOLKIT_CONFIG` | `--config` | last | T |
| `config.global-file` | path | $XDG_CONFIG_HOME/pin-toolkit/config.toml | — | `PIN_TOOLKIT_GLOBAL_CONFIG` | `--global-config` | — | T |
| `config.group-files` | strings | [] | — | — | — | — | - |
| `remote-read-hosts` | hosts | the primary, unless a shared SaaS host | — | — | — | — | - |
| `no-config` | bool | false | C | — | `--no-config` | — | - |
| `only` | plugin ids | — | E C | `PIN_TOOLKIT_ONLY` | `--only` | last | - |
| `skip` | plugin ids | — | E C | `PIN_TOOLKIT_SKIP` | `--skip` | last | - |
| `dry-run` | bool | false | C | — | `--dry-run` | — | - |
| `check` | bool | false | C | — | `--check` | — | - |
| `repo-root` | bool | false | C | — | `--repo-root` | — | - |
<!-- keys:end -->

Renamed keys are rejected as unknown; renamed env vars are ignored with a
warning. There is no compatibility alias. The old and new names, and the
other changes of that release, are listed in the design spec
([`docs/superpowers/specs/2026-11-09-pin-toolkit-design.md`](docs/superpowers/specs/2026-11-09-pin-toolkit-design.md),
§7.1, "As built (K, config consolidation …)", the "Renamed …" item).

**No flag** (file or env only): `pin.release-age-*`, `moved-tags.git-exact`,
`moved-tags.image-exact`, `moved-tags.floating`, `limits.http-*`,
`limits.helper-*`, `limits.retry-*`, `trust-gitlab-registry`. **Repository
file only**: `pin.own`, `moved-tags.rules`, `plugins.<id>.run`/`files`/`ignore`,
`gitlab-hosts`, `aliases`. **Not in a repository file**: `hosts`,
`trusted-registries` (global file, environment and `--trusted-registry`) and
`trust-gitlab-registry`. **CLI only**: `moved-tags.accept`
(`--accept-moved`), `no-config`, `dry-run`, `check`, `repo-root`. `--pin` and
`--image-path` have a flag but no env variable; `pin.style` has no flag of
its own, `--pin STYLE` sets it.

**The variable pass** reads `variables` (environment and
command line only) and `strict-resolution` (every layer; `false` resolves
the project model leniently, as GitLab does). `plugins.gitlab-ci.strict-resolution`
(global and repository files) sets it for GitLab CI alone: the higher layer
of the two keys decides, on the same layer the plugin key (so
`--no-strict-resolution` beats a repository `plugins.gitlab-ci.strict-resolution = true`);
`config show` lists it while it decides. `limits.project-units` (global
file, environment and command line) caps the work units of one project
model; a unit costs about 20 B of heap, so the default (19 500 000) keeps two
models alive within about 0.5 GB of heap for usual files (long variable values
need up to twice that, and a hostile followed file
reaches about 40 B per unit, 1.3 GB for a run at the default), and a larger
value is an informed opt-in for large configs. What each one changes is in
[CI variables](#ci-variables). A weakening `strict-resolution` is named on
stderr: the guard warning for an environment variable or flag, a warning for
a repository file that sets it, and, in a nested project, the nested-project
warning.

#### Merge rules

Layers apply in the order of the [Configuration](#configuration) list; the
later layer is the higher one.

- **Scalars** (bool, number, enum, path): the highest layer that sets the
  key wins.
- **Replace**: a higher layer replaces the whole value of `hosts`,
  `plugins.<id>.files`, `plugins.gitlab-ci.gitlab-hosts`,
  `plugins.helm.aliases` (the whole table), `moved-tags.rules` and `pin.own`.
- **Per project**: `plugins.gitlab-ci.sources` entries merge per project
  key; a repository entry and a global entry of the same project are both
  kept (the repository's serves only the repository's own files).
- **Nearest file list**: `plugins.<id>.ignore`, `plugins.gitlab-ci.image-paths`
  and `trusted-registries`. The nearest file layer that sets the key (the
  repository, then the group files innermost first, then the global file)
  replaces every farther value; `[]` clears. The environment and the command
  line add to the result (`image-paths` drops duplicates).
- **Rules**: `pin.rules` entries of every layer apply together, ordered by
  layer and specificity, not replaced (see [Pinning policy](#pinning-policy)).

#### Interactions

- `--accept-moved` with `moved-tags`: it turns a `block` into `warn` for
  one run; the other values of `moved-tags` still apply.
- An env value wins over the repository file (env is a higher layer). An
  env or CLI value of a supply-chain guard key (class P: `pin.min-age-days`,
  `pin.release-age-unknown`, `pin.release-age-undated`, `moved-tags.git-exact`,
  `moved-tags.image-exact`, `moved-tags.floating`, `--accept-moved`; and
  `pin.release-age-releases`, class L) that is
  weaker than the value the defaults and the config files give is named once
  on stderr, with the key and the variable or flag that set it, never the
  value: repo `image-exact = "block"` with `PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT=warn`
  prints
  `pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT weakens moved-tags.image-exact below the defaults and config files`.
  Weaker is a lower `min-age-days`, `allow` instead of `block`, an action
  lower in `block` > `warn` > `quiet`, `--accept-moved`,
  `release-age-releases = false` over `true` while `min-age-days` is above
  `0`, and for
  `release-age-undated` the value that lets an undated tag pass
  (`commit-date` when `release-age-unknown` is `block`, `unknown` when it
  is `allow`), but only when the pair of `release-age-unknown` and
  `release-age-undated` is weaker overall too, ranked `allow` + `unknown` <
  any `commit-date` < `block` + `unknown` (so `block` + `commit-date` over
  the defaults is not named). When the flag and the variable both set a
  key, the flag wins and is the one named.
- `pin.release-age-undated = "commit-date"` dates a GitLab tag that has
  no other date; `unknown` leaves it to `pin.release-age-unknown`.
- `pin.release-age-releases = false` drops the release dates: a GitLab tag
  is then dated by its tagger date alone (annotated tags; the tag's author
  sets it), else as `pin.release-age-undated` says. With
  `pin.release-age-unknown = "block"` GitLab versions without a date are
  blocked; with `allow` (the default) they pass the age guard. An env value
  `false` over `true` is therefore named as a weakening (above) while
  `pin.min-age-days` is above `0`, also when it follows the `releases: not
  readable (403)` hint ([Release age guard](#release-age-guard)).
- `pin.min-age-days = 0`: no age check, and no Releases API call.
- `--only`/`--skip` with `plugins.<id>.run`: in all-plugins mode a compiled-in
  plugin runs only if `--only` (when given) names it, `--skip` does not name it,
  **and** its `run` is not `false`. `--only` does not override `run = false`
  (the run says so once on stderr, exit unaffected:
  `pin-toolkit: warning: plugin gitlab-ci is named by --only/PIN_TOOLKIT_ONLY but plugins.gitlab-ci.run = false: nothing ran for it`),
  and `--skip` wins over `--only`. If no plugin is left, the run does nothing
  and exits `0` (`pinned: 0, …`). To run a plugin with `run = false`, use its
  subcommand (`pin-toolkit gitlab-ci`): a subcommand or alias ignores `run` and
  `PIN_TOOLKIT_ONLY`/`PIN_TOOLKIT_SKIP`; `--only`/`--skip` together with it exit
  `2`. `pin-toolkit plugins` shows the result (`gitlab-ci: disabled`).
- `--pin` is the closest layer for the style and for its rules: `--pin off`
  beats every `style` of the file, and a `--pin SELECTOR=STYLE` rule beats
  every rule of the file, however specific (see
  [Pinning policy](#pinning-policy)).
- `--check` implies `--dry-run` and exits `1` when anything would change.
- `--config FILE`, `--no-config` and `PIN_TOOLKIT_CONFIG`: `--no-config`
  reads neither file; `--config` replaces only the repository path.
  Bypassing an existing `.pin-toolkit.toml` is named on stderr (see
  [Guards, and what weakens them](#guards-and-what-weakens-them)).

### Environment

Every supported `PIN_TOOLKIT_*` variable is listed in the Env column of the
[Settings reference](#settings-reference).

- Boolean variables take `true`, `false`, `1` or `0`, in any case; the
  other kinds are exact lowercase (`BLOCK` is rejected). An empty value
  counts as unset.
- A bad value exits `2` and the message does not repeat the value, e.g.
  `PIN_TOOLKIT_UPDATE: expected true, false, 1 or 0`,
  `PIN_TOOLKIT_CONCURRENCY: expected an integer from 1 to 256`,
  `PIN_TOOLKIT_RELEASE_AGE_UNKNOWN: expected allow or block`,
  `PIN_TOOLKIT_MOVED_TAGS_FLOATING: expected block, warn or quiet`,
  `PIN_TOOLKIT_RELEASE_AGE_UNDATED: expected unknown or commit-date`,
  `PIN_TOOLKIT_VERBOSITY: expected quiet, default or verbose`,
  ``PIN_TOOLKIT_GITLAB_HOST: invalid GitLab host (expected name[:port])``.
- `--accept-moved` has no variable on purpose: set in CI, it would turn
  the moved-tag guard off for every pipeline (see [Moved tags](#moved-tags)).
- `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT`, `PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT` and
  `PIN_TOOLKIT_MOVED_TAGS_FLOATING` **can weaken the guard** for every pipeline
  that sees them (a CI/CD variable reaches every job):
  `PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT=quiet` re-pins moved git version tags with
  no visible output. Each value weaker than what the defaults and the
  config files give is named on stderr on every run, e.g.
  `pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT weakens moved-tags.git-exact below the defaults and config files`;
  `pin-toolkit config show --origin` shows where each value came from.
- Any other `PIN_TOOLKIT_*` variable only warns, exit unaffected
  (GitLab exports every CI/CD variable to the job):
  `pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_VERSION`.
- `PIN_TOOLKIT_ONLY`/`PIN_TOOLKIT_SKIP` are **ignored** with a plugin
  subcommand or alias, so a CI-wide value cannot break `pin-ci`. In
  all-plugins mode an unknown id exits `2`, as on the CLI.

`PIN_TOOLKIT_GLOBAL_CONFIG` names the global file in CI, and
`PIN_TOOLKIT_GROUP_CONFIG_IN_CI` turns group files on there (see
[Group config](#group-config)).

Credentials are read from the environment too, see
[GitLab hosts and auth](#gitlab-hosts-and-auth) and
[Per-host logins](#per-host-logins). Nothing secret is written to files or
logs. `SSL_CERT_FILE` and `SSL_CERT_DIR` are read too, see
[TLS trust](#tls-trust).

### Checking a file and the schema

`pin-toolkit config check [--global|--repo] FILE` parses one file with the
same rules as a run, offline: no environment or command-line layers and no
network. `--repo` is the default. A valid file prints `FILE: ok` and exits
`0`; an invalid one exits `2` with the message a run would give.

With `--repo`, a file in a [group folder](#group-config) (in or below a
`trusted-groups` entry, below `$HOME`, not inside a repository) is checked
with the group schema, which allows the trust keys. To tell, the check reads
the global file a run would read (`--global-config`,
`PIN_TOOLKIT_GLOBAL_CONFIG`, else the default file outside CI), so an error
there exits `2` as well: a relative `PIN_TOOLKIT_GLOBAL_CONFIG`
(`PIN_TOOLKIT_GLOBAL_CONFIG: expected an absolute path`), a named file that
is missing, or an invalid global file. `--global` reads no global file but
FILE.

`pin-toolkit config schema [--global|--repo]` prints the JSON Schema of the
file. The committed copies are `crates/pin-toolkit/schemas/global.schema.json`
and `crates/pin-toolkit/schemas/repo.schema.json`. For completion in an
editor that reads taplo or Even Better TOML, put this first line in
`.pin-toolkit.toml`, with the tag of your version:

```toml
#:schema https://raw.githubusercontent.com/GRBurst/pin-toolkit/v<version>/crates/pin-toolkit/schemas/repo.schema.json
```

Offline, point the editor at a local file written by `config schema --repo`.

### TLS trust

Every HTTPS connection (registries, token endpoints, the Docker Hub
API, the GitLab API) trusts:

1. the bundled Mozilla roots ([webpki-roots](https://crates.io/crates/webpki-roots)), always;
2. the system roots: when `SSL_CERT_FILE` (a file) or `SSL_CERT_DIR`
   (directories, `:`-separated) is set and non-empty, the certificates
   found there **instead of** the platform store (as with OpenSSL);
   otherwise the platform store (the macOS keychain; on Linux the bundle
   OpenSSL uses, e.g. `/etc/ssl/certs/ca-certificates.crt`);
3. for one host only, the `ca-file` of its
   [`[hosts."<host>"]`](#global-config-file) binding (`kind = "oci"`, or
   `kind = "gitlab"` next to its `token-env`).

So a private CA installed in the system store (`update-ca-certificates`,
the macOS keychain) or named by `SSL_CERT_FILE` works without any
configuration. As the bundled roots always stay, `SSL_CERT_FILE` may hold
only the private CA — in the [CI image](#ci-image), which sets
`SSL_CERT_FILE` to its own bundle, point it at a file with your CA (a
GitLab CI/CD *file* variable).

- A missing or unreadable `SSL_CERT_FILE` or `SSL_CERT_DIR` is not an
  error: the bundled roots remain, and `--debug` says what was loaded
  (`tls roots: …`). (An empty `SSL_CERT_FILE` also leaves only the
  bundled roots: the platform store is skipped.) `NIX_SSL_CERT_FILE`, `REQUESTS_CA_BUNDLE` and
  `CURL_CA_BUNDLE` are not read (only passed to credential helpers).
- A `ca-file` holds one or more PEM `CERTIFICATE` blocks (other blocks
  are skipped; DER is not supported). It is trusted in addition to the
  roots above for connections to that host **name** — any port, any
  case — whichever client connects (registry, token endpoint, GitLab
  API). A redirect or token realm on another host does not trust it,
  unless that host has its own `ca-file`.
- The `[hosts]` key of a `ca-file` is the host name the client
  **connects to**. Docker Hub references (`alpine`, `docker.io/…`)
  connect to `registry-1.docker.io`, `auth.docker.io` (tokens) and
  `hub.docker.com` (the Hub API), so a `[hosts."docker.io"]` `ca-file` is
  never used and the lookup fails with `TLS: unknown certificate issuer`.
  Key the CA under those host names, or — e.g. behind a TLS-inspecting
  proxy, which re-signs every host — name it in `SSL_CERT_FILE`.
- A `ca-file` holds the **issuing CA**, not a self-signed server
  certificate marked `CA:TRUE` (the default of `openssl req -x509`):
  such a certificate is refused as the server's own certificate
  (`TLS: invalid certificate`), unlike Docker, Go or curl. Sign the
  server certificate with a CA and put the CA in the `ca-file`, or make
  the self-signed certificate without `CA:TRUE` (e.g. `openssl req -x509
  … -addext basicConstraints=critical,CA:FALSE`); then it can be its
  own `ca-file`.
- Every `ca-file` is read at the start of a run (`config show` never
  reads it). An unreadable file, invalid PEM, a file without a
  certificate or an unusable certificate exits `2`, naming the file but
  never its content:
  `pin-toolkit: hosts."registry.example.com".ca-file: /etc/ssl/corp.pem: no PEM certificate`.
- A certificate that is not trusted makes the reference `unresolved`
  (exit `1`) with a fixed reason at the end of the message, e.g.
  `error sending request: TLS: unknown certificate issuer`; the others
  are `certificate not valid for this host`, `certificate expired`,
  `certificate not valid yet`,
  `invalid certificate` and `handshake failed`.

## Security

What leaves the machine, to whom, and what limits it. The table lists
every key that sends a credential, widens trust or can leak data (classes
C, T and L of the [Settings reference](#settings-reference)). `--help` ends
with a short version of this section.

<!-- security:begin -->
| Key | What leaves the machine | To whom | Mitigation | Layers |
|---|---|---|---|---|
| `gitlab-host` | GitLab API requests (tag lists, branches, releases) and the GitLab token for the primary host | the primary GitLab host only | Not settable in a repository file; in CI (`CI_SERVER_HOST` set) the global value is ignored (a warning names both hosts when they differ); `--gitlab-host` and `PIN_TOOLKIT_GITLAB_HOST` still win in CI | G E C |
| `hosts.<host>.kind` | nothing by itself: it selects how the host is used | — | only the global file has `[hosts]`; a repository file that sets it exits `2` | G |
| `hosts.<host>.token-env` | the value of the named variable, as `PRIVATE-TOKEN` (`gitlab` kind) | that host only | a variable name only: a value that looks like a token exits `2` and is not printed; a binding grants a credential, not a lookup; the job-scoped CI secrets `CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`, `CI_DEPENDENCY_PROXY_PASSWORD` and `CI_DEPLOY_PASSWORD` cannot be bound (exit `2`) | G |
| `hosts.<host>.username-env` | the value of the named variable, as the user name of the login for the Helm repositories on that host (Basic, with `password-env`) | that host and port only, over https; not after a redirect to another host or port | variable names only; a token-shaped value or a job-scoped CI secret exits `2`, as for `token-env`; an `http` repository on that host is refused. A user name is not treated as a secret: put a token into `password-env` | G |
| `hosts.<host>.password-env` | the value of the named variable, as the password of the login for the Helm repositories on that host | as for `username-env` | as for `username-env`; no credential helper sees the value | G |
| `hosts.<host>.ca-file` | nothing secret; the certificates in the file are trusted for that host | that host only | an absolute path; a relative path exits `2`; see [TLS trust](#tls-trust) | G |
| `hosts.<host>.registry` | registry lookups whose text comes from followed files may go to `{registry}/{project path}` of a project on that GitLab host (its own registry path in a local run) | that registry path | `kind = "gitlab"` only; `host[:port]`; a public registry, a secret-looking value or a binding of gitlab.com exits `2`; errors name the key, never the value | G |
| `hosts.<host>.remote-reads` | remote reads (requests a repository's files turn on, such as `own-path-api` or `plugins.gitlab-ci.api-includes`) with the token bound to that host, if any | that GitLab host | `kind = "gitlab"` only; without it only the primary GitLab host is allowed, and not gitlab.com (a shared SaaS host); `false` refuses the primary; `config show` prints the allowed hosts as `# remote-read-hosts` | G |
| `hosts.<host>.remote-read-paths` | remote reads to that host, only for projects below one of the prefixes | that GitLab host | `kind = "gitlab"` only; whole path segments, no globs or percent-decoding; an invalid entry, `[]` or `remote-reads = false` exits `2` without printing the entry; set, it implies `remote-reads = true` (shown as `# global (remote-read-paths)`); recommended on gitlab.com | G |
| `trusted-groups` | nothing by itself: it names the folders whose group `.pin-toolkit.toml` files (outside a repository) configure the repositories below them, their `trusted-registries` and `trust-gitlab-registry` included, and whose direct child checkouts serve includes locally, whoever owns them | — | global file only (a repository file that sets it exits `2`); entries are folders below `$HOME`; group files are ignored in CI unless `group-config-in-ci` is on | G |
| `group-config-in-ci` | nothing by itself: in CI it lets the group files of trusted folders above the checkout configure the run | — | off by default; needs a global config named with `--global-config` or `PIN_TOOLKIT_GLOBAL_CONFIG`; anyone who can write a `.pin-toolkit.toml` there configures your CI runs | G E C |
| `trusted-registries` | registry lookups whose text comes from followed files (another project's files, possibly secrets) may go to these registry prefixes; their references count as own for `whose` rules | the listed registry prefixes | not settable in a repository file (exit `2`); an entry naming a whole public registry (`docker.io`, `*.gcr.io`, …) without a path exits `2`; errors name the key or flag and the entry index, never its value | G F E C |
| `trust-gitlab-registry` | the same as `trusted-registries`, for every path on the registry host of a self-managed GitLab's derived own path (other groups' images included) | that registry host | off by default; never adds a public registry (`registry.gitlab.com` stays per project); not settable in a repository file (exit `2`) | G F E |
| `own-path-api` | one request to the GitLab projects API of the project's origin host for its container registry path, with that host's credential ([Credentials](#credentials)) | the origin host, only when it is the primary GitLab host or bound in the global `[hosts]` and allowed for remote reads | off by default; asked only when gitlab.com, the CI job's `CI_REGISTRY_IMAGE` or `[hosts] registry` give no path; a redirect is not followed | G F R E C |
| `plugins.<id>.follow` | a read of each external include (`project:`, `component:`) from the local copy or, with `api-includes`, the GitLab Files API | the include's GitLab host, only as the API rules allow | `follow = false` reads nothing, local or remote, and the variable uses of such pipelines are skipped; `--no-follow` sets it per run | F R E C |
| `plugins.gitlab-ci.api-includes` | GitLab Files API requests for included `project:` and `component:` files, with that host's credential | the include's GitLab host, only if it is allowed for remote reads | off by default; a repository file's `true` applies only as `repo-remote-reads` decides; a redirect is not followed | G F R E C |
| `plugins.gitlab-ci.api-sources` | GitLab Files API requests for included files through the URL entries of `[plugins.gitlab-ci.sources]`, with the URL host's credential | the URL's GitLab host, only if it is allowed for remote reads | off by default; a repository file's `true` applies only as `repo-remote-reads` decides; a redirect is not followed | G F R E C |
| `plugins.gitlab-ci.check-upstream` | GitLab Files API requests for included files at a branch that a local copy has, with that host's credential | the GitLab host of the copy's `origin`, only if it is allowed for remote reads | off by default; a repository file's `true` applies only as `repo-remote-reads` decides; a redirect is not followed; when GitLab cannot be asked, the copy is read | G F R E C |
| `plugins.gitlab-ci.sources.<project>` | nothing by itself: with `api-sources`, included files of that project are read from the URL's GitLab host, with that host's credential | the URL's GitLab host, only if it is allowed for remote reads | `https` only; no credentials, query, fragment or `.git` suffix; a repository file names URLs only (a local path exits `2`); merged per project key; errors and notes name the key, never the value; `config show` prints the value | G F R |
| `send-followed-text` | registry lookups whose text comes from followed files may go to registries that are not trusted | those registries | off by default; global file only; a `trust` warning names the hosts it was sent to | G E C |
| `repo-remote-reads.mode` | nothing by itself: it decides whether a repository's own remote-read switch (`own-path-api`, `plugins.gitlab-ci.api-includes`, `api-sources`, `check-upstream`) may send a request | — | a repository file that sets it exits `2`; `allow` is the default; see [Remote reads](#remote-reads) | G E C |
| `repo-remote-reads.allow` | nothing by itself: the repositories it names may have their remote-read switches (those four) turned on without a prompt | — | global file only (a repository file that sets it exits `2`); an entry is checked when the file is read; see [Remote reads](#remote-reads) | G |
| `repo-remote-reads.deny` | nothing by itself: the repositories it names have their remote-read switches refused | — | global file only (a repository file that sets it exits `2`); a deny entry wins over an allow entry; see [Remote reads](#remote-reads) | G |
| `pin.release-age-releases` | a request to the GitLab Releases API for each project, with that host's token | the host of the tag list (same token) | `false` turns it off; only requested with `--update`, `--min-age-days` > 0 and a candidate tag | F R E |
| `pin.own` | nothing: it marks references on these registry prefixes as own for `whose` rules | — | own, not trusted: it never makes a registry a trusted destination; an entry naming a whole public registry (`docker.io`, `*.gcr.io`, …) without a path exits `2`; errors name the entry index, never its value | F R |
| `plugins.gitlab-ci.gitlab-hosts` | requests to each listed host, with the credential [Credentials](#credentials) gives that host (`CI_JOB_TOKEN` if it is `CI_SERVER_HOST`, else a `[hosts]` binding, else anonymous) | the listed hosts | a list carries no credential; a repository file can name a host but cannot bind one | F R |
| `plugins.helm.aliases.<name>` | a request for the `index.yaml` (`https`, `http`) or the tag list (`oci`) of the repository, when a chart dependency names the alias; with the login that the global file or the Docker credential chain has for that host | the alias's host | no credentials, query or fragment in the URL; `https`, `http` or `oci` only; an alias can name a host but cannot bind a login | F R |
| `debug` | stderr: request URLs (hosts, repository and project paths; user info and fragment removed, query values outside a fixed list redacted), retries, local file paths, and which source each credential came from — never a request header, a body or a credential value | whoever reads the terminal or CI log | off by default; see [Debugging](#debugging---debug) | E C |
| `config.repo-file` | nothing sent; the file decides which hosts, plugins and guards apply | — | the file is reviewed with the code; it cannot bind a credential or set the primary host | E C |
| `config.global-file` | nothing sent; its `[hosts]` bindings and `ca-file` are trusted | — | read only from `$XDG_CONFIG_HOME/pin-toolkit/config.toml` or `$HOME/.config/pin-toolkit/config.toml` (absolute paths) | — |
| `state.remote-reads-file` | nothing sent; the file lists the remote-read answers remembered for repositories and hosts | — | never read or written in CI; `XDG_STATE_HOME` is used only when absolute, else `$HOME/.local/state` (absolute); see [Remote reads](#remote-reads) | — |
<!-- security:end -->

### Credentials

**GitLab** (one rule per host, first match wins):

- `GITLAB_TOKEN` is sent as `PRIVATE-TOKEN` to the primary host only:
  `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` > the global file's `gitlab-host` >
  `GITLAB_URI` > `CI_SERVER_HOST` > `gitlab.com`. A repository file cannot set
  it. In a CI job (`CI_SERVER_HOST` set) the global file's `gitlab-host` is
  ignored, but `--gitlab-host` and `PIN_TOOLKIT_GITLAB_HOST` still win, so
  whoever can set a CI/CD variable can move `GITLAB_TOKEN` to another host.
  Without a global file (or with `--no-config`) the token falls back to `GITLAB_URI`,
  `CI_SERVER_HOST` or `gitlab.com`.
- `CI_JOB_TOKEN` is sent as `JOB-TOKEN` to `CI_SERVER_HOST` only.
- A `[hosts]` `token-env` in the global file sends its variable's value as
  `PRIVATE-TOKEN` to the one host it binds, and to no other host. It cannot
  name a job-scoped CI secret (`CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`,
  `CI_DEPENDENCY_PROXY_PASSWORD`, `CI_DEPLOY_PASSWORD`); exit `2`.
- Every other GitLab host is queried **anonymously**. A repository file can
  name GitLab hosts (`plugins.gitlab-ci.gitlab-hosts`) and helm repositories
  (`plugins.helm.aliases`) but can never bind a credential to them; a named
  host still gets whatever credential the environment or the global file holds
  for it.

**Registries** (per host, the Docker credential chain):

- Logins come from the Docker/Podman credential chain, first file wins:
  `$REGISTRY_AUTH_FILE`, `$DOCKER_CONFIG/config.json`, `containers/auth.json`
  under `$XDG_RUNTIME_DIR` and `$XDG_CONFIG_HOME` (else `~/.config`), then
  `~/.docker/config.json`; per file `credHelpers`, repository-path `auths`,
  `credsStore`, host `auths`. A login is used only for the host (or
  repository path) it is stored for, and for the token service that host names
  in its challenge, which may be another host (e.g. `auth.docker.io`).
  A redirect to another host or port is followed without the login, and so is
  every hop after it; a redirect from https to http is refused. A Helm
  repository gets only the login of its `kind = "helm-repo"` binding, by the
  same redirect rule.
  Credential helpers (`docker-credential-<name>`) run from absolute `PATH`
  directories with a reduced environment, only after a challenge from that
  host; see [Per-host logins](#per-host-logins).
- `DOCKERHUB_USER` and `DOCKERHUB_TOKEN` go to Docker Hub only;
  `GITHUB_TOKEN` goes to `ghcr.io` only.
- Every other registry is queried anonymously.

### Local reads

A local checkout can serve an include without any request, so what it holds is
read as followed text (guarded like text from the API, never written):

- Only git objects at a ref are read, never the working tree or the index, and
  nothing is written to a checkout.
- Symlinks: entries of a listed folder that are links are skipped, a `.git`
  link is judged by the link's own owner, tree entries that are links are not
  files.
- Ownership follows git's `safe.directory` idea: your files and root's are
  accepted; another user's only as a direct child of a listed `trusted-groups`
  folder.
- Repositories of the run are trusted as the run is: an unpacked archive inside
  the run folder with a `.git` naming a project serves that project's includes.
- Hostile git files: files that are not regular files are refused, replace
  refs are ignored, objects are checked against their ids, git configs are read
  isolated (no includes, nothing executed).
- Residual: a git file swapped between its check and its read, and the time a
  crafted or large pack can cost (also from a plain `git clone`), bounded by the
  limits in [Project sources](#project-sources).

### Trust

- `ca-file` (global file, `[hosts]`) trusts the certificates in a PEM file
  for that one host. [TLS trust](#tls-trust) lists the variables that
  widen trust for every host (`SSL_CERT_FILE`, `SSL_CERT_DIR`).
- The global file is trusted, because it can bind credentials. It is read
  only from `$XDG_CONFIG_HOME/pin-toolkit/` or `$HOME/.config/pin-toolkit/`
  (absolute paths); a repository file cannot do either.
- `--config`, `PIN_TOOLKIT_CONFIG` and `--no-config` choose the repository
  file or none; see [Configuration](#configuration).
- **Own and ours.** A rule's `whose` selector asks whether a reference is
  *own*. A reference is **ours** when it is on a trusted registry (below),
  on the project's own registry path (below), on that path's whole host with
  `trust-gitlab-registry`, or, for a component or include, in a project on
  the project's own GitLab server: the host of its `origin`, when that host
  is not gitlab.com and is the primary GitLab host or is bound in the global
  `[hosts]` (`token-env` or `registry`; a host that only a repository's
  `gitlab-hosts` adds never counts). It is **own** when it is ours or under
  a `pin.own` entry. Everything else is third-party. In this build these
  inputs decide `whose` and nothing else.
- **`trusted-registries`** (global file or a group file, `PIN_TOOLKIT_TRUSTED_REGISTRIES`
  as a comma list, `--trusted-registry` repeatable; the nearest file's list
  replaces the farther ones, the environment and command line add; never
  in a repository file, which exits `2`) lists registry prefixes that are
  ours. An entry is `host[:port][/path]`: the host is case-insensitive, a
  `:443` is dropped and Docker Hub's aliases count as `docker.io`; the path
  is lowercase segments of `a-z`, `0-9`, `.`, `_` and `-`, without a
  trailing `/`, and covers whole segments (`ghcr.io/acme` covers
  `ghcr.io/acme/app`, not `ghcr.io/acme-evil/app`). An entry without a port
  covers every port of the host; one with a port covers that port only.
- **Public registries.** An entry that names a whole public registry
  exits `2`, because anyone can publish there: `docker.io`, `ghcr.io`,
  `quay.io`, `registry.gitlab.com`, `gcr.io`, `*.gcr.io`, `*.pkg.dev`,
  `public.ecr.aws`, `mcr.microsoft.com`, `registry.k8s.io`, `nvcr.io`,
  `cgr.dev`, `docker.elastic.co`, `lscr.io` and a few more (the list is
  `PUBLIC_REGISTRIES` in `pin_core::registry_host`). Name a path:
  `pin-toolkit: --trusted-registry[0] would trust a whole public registry
  (docker.io); name a path (e.g. docker.io/myorg)`. The list is a guard
  against typos, not a security boundary: a public registry that is not on
  it is accepted without a path, and a path on a listed registry is accepted
  as written, so check what you trust. The same rule holds for `pin.own`
  and, as a host, for `[hosts] registry`; messages name the key (or flag)
  and the entry's index, never its value.
- **`pin.own`** (repository file) lists registry prefixes, and for components
  and includes GitLab hosts or projects (`gitlab.example.com/group`), that
  count as own for this project's `whose` rules. It changes `whose` only: an
  `own` entry is never ours, so it never makes a registry a trusted
  destination.
- **The own registry path.** Besides the configured entries, a project's own
  registry path is ours. It is derived from the project's `origin` remote,
  in this order, the first step that gives a path wins:
  1. an origin on gitlab.com: `registry.gitlab.com/{path}` (lowercased;
     no request);
  2. in GitLab CI, for this project on this server (`GITLAB_CI=true`,
     `CI_PROJECT_PATH` and `CI_SERVER_HOST` equal to the origin's):
     `CI_REGISTRY_IMAGE`;
  2b. a global `[hosts."{origin host}"]` with `registry = "host[:port]"`:
     `{registry}/{path}` (lowercased; no request);
  3. with `own-path-api` on, the GitLab projects API of the origin host (see
     [Remote reads](#remote-reads));
  4. otherwise no path.

  A path on a public registry (from `CI_REGISTRY_IMAGE`, `registry` or the
  API) is refused; `registry.gitlab.com` in step 1 is the one exception,
  because its path is per project. The path is looked up only when a `whose`
  rule can apply to the kind being decided and no configured entry already
  decides the reference. Without a path only `trusted-registries` and
  `pin.own` count, and a run that needs the path says so on stderr, once per
  project: a warning when something is wrong
  (`pin-toolkit: warning: own registry path of . unknown (no origin remote);
  only trusted-registries count`, also for an origin host that is neither
  the primary nor bound, or an answer of the API that failed), a note with
  `-v` when it is the configured state (`own-path-api = false`, a host or
  project not allowed for remote reads, an invalid project path, a moved
  project):
  `pin-toolkit: note: own registry path of . unknown (own-path-api = false)`.
  With `-v` a known path is named too:
  `pin-toolkit: note: own registry path of .: registry.example.com:5050/acme/app (from [hosts] registry)`.
  `{from}` is `gitlab.com`, `CI_REGISTRY_IMAGE`, `[hosts] registry` or
  `projects API`.
- **`trust-gitlab-registry`** (global file, a group file, or
  `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY`; no flag, never in a repository file)
  makes every path on the registry host of the derived own path ours, other
  groups' images included. It never adds a public registry, and it
  does nothing on gitlab.com, where `registry.gitlab.com` stays per project.
  When it is on and there is no derived path, it has no effect, and the run
  says so once per project:
  `pin-toolkit: warning: project .: trust-gitlab-registry has no effect: the own registry path is unknown (own-path-api = false; set registry in [hosts."gitlab.example.com"] of the global config)`;
  on gitlab.com, with `-v`:
  `pin-toolkit: note: project .: trust-gitlab-registry has no effect on gitlab.com`.
- **The origin is trusted input.** It is read from the project's own
  `.git/config`, and only when the `.git` entry, and behind a `.git` file
  the git directory and the common directory, are owned by you or root, and
  the git files read (the `.git` file, `commondir`, `config`) are regular
  files of at most 1 MiB. Else the project has no origin (so no derived
  path and no own GitLab server). A run no `whose` rule asks about prints
  nothing; one that does gets the unknown-path warning once per project,
  with the refusal as its reason, e.g.
  `pin-toolkit: warning: own registry path of . unknown (origin not read: its git directory is not owned by you or root); only trusted-registries count`
  (the other reasons read `a git file (.git, commondir or config) is not a
  regular file` and `… is larger than 1 MiB`).
  What a directory you own says is believed: a checkout or an unpacked
  archive with a `.git/config` that names another origin makes that origin's
  registry path on the primary host "ours". A folder outside a git
  repository has no origin.
- **CI/CD variables.** `PIN_TOOLKIT_TRUSTED_REGISTRIES`,
  `PIN_TOOLKIT_OWN_PATH_API` and `PIN_TOOLKIT_TRUST_GITLAB_REGISTRY` are
  environment input like the others, so CI/CD variables, including the
  `variables:` of a repository's own `.gitlab-ci.yml`, can set them. That is by
  design (the repository owns its pipeline); the rule that a repository
  file cannot set `trusted-registries` or `trust-gitlab-registry` is about
  the committed config file.

**Refusals in group files.** A group file may set the two trust keys. Its
`[repo-remote-reads]` is refused: `` `repo-remote-reads` is a personal setting;
it is not allowed in a group config (a repository cannot loosen its own gate;
see README "Remote reads") ``. A global-only key such as `hosts` is refused
with `` `hosts` is a global-only key; it is not allowed in a group config ``.
A group file that another user owns, or that is a symbolic link or not a
regular file, is a config error of every project below it:
`pin-toolkit: {file}: not owned by you or root (a group config file must be;
fix its owner or remove the folder from trusted-groups)`. A `trusted-groups`
entry that is not a folder below `$HOME` is named by its index, never by its
value: `{global config path}: trusted-groups[<i>] must be a folder below $HOME`.
`--config` and `PIN_TOOLKIT_CONFIG` drop the group files, and a run says so
with the names only: `--config bypasses 2 group config files: <names>`.
`--no-config` reads no global file at all, so it names no group files.

### Remote reads

A *remote read* is a request pin-toolkit makes only because the files it
reads ask for it, to a GitLab host those files point at, with the
credential [Credentials](#credentials) gives that host. This build has four:
the projects API request of `own-path-api`, and the GitLab Files API requests
of `api-includes`, of `api-sources` for `sources` URLs, and of
`check-upstream` for includes that a local checkout has. Their switches are off
by default and a host list limits where they may go.

- **`plugins.<id>.follow`** (default on; `--follow`, `--no-follow`,
  `PIN_TOOLKIT_FOLLOW`) is the switch of the reads that a run's files ask for:
  `follow = false` reads no `project:` or `component:` include, local or
  remote (`local:` includes are still read), and skips the variable uses of such pipelines.
- **`plugins.gitlab-ci.api-includes`** (default off; `--api-includes`,
  `--no-api-includes`, `PIN_TOOLKIT_API_INCLUDES`) reads the `project:` and
  `component:` includes of a run file, and the includes inside them, with
  `GET /projects/{path}/repository/files/{file}/raw?ref={ref}` and the host's
  credential. Only the include's host is asked, and only where the host is
  allowed (below). A file of more than 1 MiB, one that is not UTF-8, or one
  that fails gives `include <label> could not be read (<why>)`. A redirect is
  not followed. At most 150 files are requested per project and plugin.
- **`plugins.gitlab-ci.api-sources`** (default off; `--api-sources`,
  `--no-api-sources`, `PIN_TOOLKIT_API_SOURCES`) reads the included files of
  a `sources` URL from that URL's host, with `GET /projects/{path}/repository/
  files/{file}/raw?ref={ref}` and that host's credential. The host is the URL's
  host, and it must be allowed (below). A redirect is not followed: a `3xx`
  passes the entry over. A repository's `true` applies only as
  `repo-remote-reads` decides; a global `true` applies without a prompt, as
  `api-includes` does. See [Project sources](#project-sources).
- **`plugins.gitlab-ci.check-upstream`** (default off; `--check-upstream`,
  `--no-check-upstream`, `PIN_TOOLKIT_CHECK_UPSTREAM`) asks GitLab before a
  [local checkout](#local-checkouts) is read, because a checkout is only as new
  as your last fetch. It adds requests only for files that a checkout has: one
  that no checkout has is still read only with `api-includes`.
  - **What is asked.** A file found at a branch, or at the default branch, from
    the host and project of the checkout's `origin`, with that host's
    credential. A tag or a commit id is read from the checkout with no request.
    The host must be the primary host or in the repository's `gitlab-hosts`,
    and allowed for remote reads (below). A redirect is not followed. A
    `sources` URL is read as before.
  - **The fallback.** GitLab's text is used when there is one. Else the
    checkout is read, and a `follow` warning says `<project>@<ref>: read from
    the local copy at <commit>; GitLab could not be asked (<why>)`. It is only
    a `-v` note for a redirect (`project moved`) and for a 401, 403 or 404
    without a credential. So two cases are silent without `-v`, and the old
    checkout can then pin a variable that GitLab's file reads: a redirect also
    to a request with a token (a renamed project, for as long as the include and
    the checkout's `origin` name the old path; `api-includes` skips the uses
    instead), and a `[hosts]`
    `token-env` whose variable is not set in this shell, where the note asks
    you to bind the host although it is bound.
  - **Not asked.** Where the host or project is not allowed, `-v` says `…;
    GitLab was not asked (<why>)` for an include written in a run file. For a
    nested include nothing is printed, also with `-v`, so a run can check only
    part of a pipeline without saying so.
  - **Lines.** With `-v`, a run-file include whose copy is read this way has
    two lines: the note that names the file, the checkout and the ref, and the
    line that says why the text is not GitLab's. When the limit of 50 `follow` warnings hides one of the warnings above, the
    summary says `<n> more follow warning(s) not shown; some say that a file
    was read from the local copy, as GitLab could not be asked`.
  - **Limits.** A file over 1 MiB in the checkout is not asked (`could not be
    read (too large)`). Of a component's two possible files only the one the
    checkout has is asked: if GitLab has since added the other one, that is not
    noticed.
  - **When GitLab does not answer** (VPN off), each asked file waits for
    `limits.http-timeout-secs` (30 s), `concurrency` (4) at a time: 10 files
    take about 90 seconds, the 150 that one project can have about 19 minutes,
    and each further project adds its own files. These times are for files
    asked together and are the least: a nested include is asked only after its
    parent was read, so each level of nesting waits again.
    `--no-check-upstream` skips that.
  - A repository's `true` applies only as `repo-remote-reads` decides. A
    checkout in a run folder is trusted as the run is: with the switch on it
    can cause a request for the project its `origin` names, at an allowed host,
    as an include can with `api-includes`.
- **`send-followed-text`** (default off; global file, environment or flag)
  lets registry lookups whose text comes from followed files go to registries
  that are not trusted. A run with the switch on prints a `trust` warning at
  the end: the hosts it was sent to, or that none was sent.

- **`own-path-api`** (default off; `own-path-api` in the global or the
  repository file, `PIN_TOOLKIT_OWN_PATH_API`, `--own-path-api` and
  `--no-own-path-api`) lets a run ask the GitLab projects API of the
  project's origin host for its container registry path
  (`GET /projects/{path}`, the field `container_registry_image_prefix`),
  step 3 of [the own registry path](#trust). It asks only when
  steps 1, 2 and 2b gave no path and a `whose` rule needs it, once per
  project and run. It asks only when all of these hold; else there is no
  request and the reason is in the stderr line of [Trust](#trust):
  - the switch is on, and this build has the gitlab-ci plugin (without it,
    `own-path-api: not built without the gitlab-ci plugin`);
  - the origin host is the primary GitLab host or is bound in the global
    `[hosts]` by `token-env` or `registry`; a host that only a repository's
    `gitlab-hosts` adds is never asked, and `remote-reads` alone does not
    bind it;
  - the host is allowed for remote reads, and its `remote-read-paths`, if it
    has any, cover the project path (below);
  - the project path is valid: two or more segments of letters, digits, `_`,
    `.` and `-`, none of them `.` or `..`. An invalid path is never
    requested (`invalid project path`); `%` is not decoded.

  A redirect is never followed: an answer of `3xx` is the note
  `project moved`, with no second request. An error status or a failed
  request gives no path and a warning (`projects API answered HTTP 403`);
  an answer that is not a valid registry path, or is on a public registry,
  is refused the same way.
- **`[hosts."h"]` keys** (global file, `kind = "gitlab"` only):
  - `registry = "host[:port]"` is the host's container registry: the own
    registry path of a project on `h` is `{registry}/{path}`, with no
    request (step 2b). No scheme or path, not a public registry, not a value
    that looks like a secret, and not on gitlab.com (`registry.gitlab.com` is
    step 1); else exit `2`, naming the key, never its value.
  - `remote-reads = true | false` allows or refuses remote reads to `h`.
    Without any entry, the primary GitLab host is allowed and no other host
    is, except that gitlab.com is never allowed by default: it is a shared
    SaaS host that serves other organisations' projects. `false` on the
    primary refuses it. `config show` prints the hosts that are allowed as
    `# remote-read-hosts = [...]`, with `--origin` the label `default`,
    `primary`, `global` or `primary+global` for what allows them.
  - `remote-read-paths = ["acme/", "acme-tools/shared"]` limits the remote
    reads to `h` to projects below one of the prefixes. A prefix is whole
    leading segments, compared case-insensitively, with an optional
    trailing `/` (`acme` covers `acme/app`, not `acme-evil/app`); no globs
    and no percent-decoding. The list must not be empty, an entry must be a
    valid prefix, and it cannot be combined with `remote-reads = false`
    (exit `2`, naming the key and the entry's index only). Setting it implies
    `remote-reads = true` (`config show --origin` says `# global
    (remote-read-paths)`).

  **Use `remote-read-paths` for gitlab.com and for every other primary host
  that serves more than your own organisation** (a shared or multi-tenant
  instance). On such a host a repository could otherwise point the token at
  any project of anyone; with the prefixes only your own namespaces are
  asked. For gitlab.com that is `[hosts."gitlab.com"]` with
  `kind = "gitlab"` and `remote-read-paths = ["acme/"]`. (`own-path-api` never
  asks gitlab.com, whose step 1 answers offline, so the entry is the safe
  setting for any remote read to a shared host.)

#### Remote reads a repository turns on

**Files below a trusted folder.** Only files in folders you list in
`trusted-groups` are trusted group files; every other `.pin-toolkit.toml`
between a listed folder and a project is treated like the project's own file
and gated like its repository file, for every project, git repositories
included, with nested entries too, whichever folder you run from. Its line or prompt names the files (for
example `../.pin-toolkit.toml, .pin-toolkit.toml`), and a remembered answer is
keyed by the folder you run from. Listing that folder itself in
`trusted-groups` makes its own file an ordinary group layer, which is not
gated. See [Group config](#group-config).

A repository's own `.pin-toolkit.toml` can switch a remote read on (`own-path-api`,
`api-includes`, `api-sources` and `check-upstream`). Whether that applies is your decision, made in the
global config file or at the prompt, and it is `allow` by default: with the
default, a repository that sets `own-path-api = true` gets the request, as it
did before this setting existed.

**The residual risk.** A repository you clone can turn these reads on in its
own `.pin-toolkit.toml`. With the default `[repo-remote-reads] mode = "allow"`,
running pin-toolkit in it then contacts your GitLab hosts that allow remote
reads, with the token you bound to them. The token never goes to a host it is
not bound to, the reads go only to hosts you allowed, and text from followed
files reaches only trusted registries; but those hosts learn that you ran the
tool, when, from where, and which projects the repository names. To decide per
repository, set `mode = "ask-once"` (asked once, the answer remembered) or
`"ask"`; to refuse, `"deny"`. In CI the repository writes the job anyway, so
this protects local runs.

Three more statements:

- **Loose folders.** A folder without git (an unpacked archive, a source
  download) has no origin. `own-path-api` never reads for it, so nothing is
  asked for it.
- **Shared hosts.** Only `gitlab.com` is treated as a shared host: no remote
  read goes to it by default, and `[hosts."gitlab.com"] remote-reads = true`
  allows it. `own-path-api` never asks gitlab.com, whose registry path is
  derived offline (step 1 of [the own registry path](#trust)). For another
  primary host that serves more than your own organisation (gitlab.gnome.org,
  salsa.debian.org, framagit.org, …), set `remote-read-paths = ["your-group/"]`
  or `remote-reads = false` on its `[hosts]` entry. A `remote-read-paths`
  prefix trusts whoever owns that namespace now: after a rename, someone else
  may register the old name.
- **What an answer covers.** An answer covers the **checkout**: its canonical
  root and its origin, not its content. A merge-request or fork branch checked
  out in an allowed checkout keeps the answer. Each worktree or moved checkout
  is asked again and leaves its old entry behind; `state export` marks such an
  entry `# root no longer exists`.

**Modes.** `[repo-remote-reads] mode` (global file, `PIN_TOOLKIT_REPO_REMOTE_READS`,
`--repo-remote-reads MODE`; the command line wins over the environment, the
environment over the file) takes one of four values. The steps below come
first, so an `allow` entry applies under every mode and a `deny` entry, a
run-wide `deny` or a remembered `never` wins:

| Mode | Applied (after the steps below) when | Not applied when |
|---|---|---|
| `allow` (default) | always | a step below says no |
| `ask` | you answer `y` at the prompt | you answer `n` or no terminal is there |
| `ask-once` | a remembered `always` covers it, or you answer `y` or `a` | you answer `n` or `v`, or no terminal is there |
| `deny` | an `allow` entry covers it, or the mode is changed to `allow` by the environment or the command line | otherwise |

The decision, in this order (the first that applies decides):

1. a `deny` entry of the global file covers the request: not applied;
2. `deny` from the environment or the command line: not applied, and it
   overrides the `allow` entries below (a lockdown run applies no repository's
   switch);
3. an `allow` entry covers the request: applied;
4. outside CI, a remembered `never` covers it: not applied, in every mode;
5. the mode.

A remembered `always` decides only under `ask-once`. A request that grows (a
new switch or host) is asked again.

**The prompt.** It appears on stderr only, once per repository per run, before
the run sends any request, and only when stdin and stderr are terminals and it
is not CI. Stdout and `--json` never change because of it: the run's stdout is
the one the same decision gives without a prompt. Under `ask-once`:

```text
pin-toolkit: repository . (gitlab.example.com/group/app at /home/u/projects/app) turns on remote reads in .pin-toolkit.toml:
pin-toolkit:   own-path-api   ask the GitLab projects API for this project's registry path
pin-toolkit: they may contact: gitlab.example.com (with your token)
pin-toolkit: allow? [y]es this run, [a]lways, [n]o this run, ne[v]er (default: no): 
```

Under `ask` the last line is `allow for this run? [y/N]: `. The answers: `y`
yes for this run; `a` yes and remembered; `n` no for this run; `v` no and
remembered. An unknown reply asks again, up to three times, then the answer is
no; end of input is no. Each `a` or `v` answer is followed by a hint with the
configuration entry that keeps it (see below).

**Without a terminal** (a pipe, a CI job, `CI` set), `ask` and `ask-once` do not
prompt: the switch is not applied and a warning says so, with both remedies:

```text
pin-toolkit: warning: project .: .pin-toolkit.toml turns on own-path-api for gitlab.example.com; not applied: no terminal to ask (repo-remote-reads = ask-once); to allow this repository, add a [[repo-remote-reads.allow]] entry for it to /home/you/.config/pin-toolkit/config.toml; to allow every project for this run, set PIN_TOOLKIT_REPO_REMOTE_READS=allow or pass --repo-remote-reads allow
```

The first remedy is one repository, for good (an entry in the global file); the
second is every project, for this run only. A remembered `never` and a `deny`
entry still hold under the second.

**The state file.** Remembered answers are kept in
`$XDG_STATE_HOME/pin-toolkit/remote-reads.toml` (`$HOME/.local/state/pin-toolkit/remote-reads.toml`
when `XDG_STATE_HOME` is unset or not absolute). It holds the root, origin,
switches, hosts and date of each `a` or `v` answer, and it is not your
configuration: pin-toolkit writes it with mode 0600 (a directory it creates gets mode 0700), and
only after a prompt answer (or `state prune`, below). It is read only when you
own it and no one else can write it: a file or directory that is group- or
other-writable is ignored with one warning, and answers then hold for that run
only. It is never read or written in CI. To revoke an answer,
delete its entry, or the file. A `never` holds in every mode.

**Declarative entries.** The global file may also list repositories:

```toml
# ~/.config/pin-toolkit/config.toml
[repo-remote-reads]
mode = "ask-once"

[[repo-remote-reads.allow]]
root = "/home/you/projects/app"
origin = "gitlab.example.com/group/app"
reads = ["own-path-api"]
hosts = ["gitlab.example.com"]

[[repo-remote-reads.deny]]
root = "/home/you/projects/stranger"
origin = "gitlab.com/someone/stranger"
```

The same with Home Manager (typed options; `settings."repo-remote-reads"`):

```nix
programs.pin-toolkit.settings."repo-remote-reads" = {
  mode = "ask-once";
  allow = [
    { root = "/home/you/projects/app"; origin = "gitlab.example.com/group/app";
      reads = [ "own-path-api" ]; hosts = [ "gitlab.example.com" ]; }
  ];
  deny = [
    { root = "/home/you/projects/stranger"; origin = "gitlab.com/someone/stranger"; }
  ];
};
```

- `root` is an absolute path; it is compared with the project's root after
  resolving symbolic links, so a link to the checkout matches it (the file
  itself keeps the path you wrote).
- `origin` is `host[:port]/path`. An omitted `origin` means any origin in a
  `deny` entry, and only a project without an origin in an `allow` entry.
- `reads` and `hosts` are omitted for every switch or every host. They are
  never empty: `reads = []` or `hosts = []` is an error (exit `2`, naming the
  key and the entry's index, never the value).
- An `allow` entry covers the switches and hosts it lists; a request that
  names more is asked again.
- Entries win over the global mode and over the state file. Only the global
  file has them: a repository file that sets `[repo-remote-reads]` exits `2`.

**Keeping answers in your configuration.** Remembered answers can be moved
into the global file, which is never written by pin-toolkit:

- `config show` adds a notice when some remembered answers are not in your
  configuration: `# 2 remembered answers are not in your configuration; run pin-toolkit state export`.
- `pin-toolkit state export` prints the answers not in the global file as
  configuration entries, with a header naming that file (under `--no-config`
  the file is not read, and the header says so), then the entries.
  `--all` prints every remembered answer. `--format toml` or `--format nix`
  chooses the text; by default it is Nix when Home Manager manages the global
  file (a link into the Nix store, or an unwritable file), else TOML. You append
  the TOML output to the global file, or save the Nix output as a module:

  ```text
  # pin-toolkit state export: 2 remembered answers not in /home/you/.config/pin-toolkit/config.toml
  # Append to that file.
  [[repo-remote-reads.allow]]
  root = "/home/you/projects/app"
  origin = "gitlab.example.com/group/app"
  reads = ["own-path-api"]
  hosts = ["gitlab.example.com"]

  # root no longer exists
  [[repo-remote-reads.deny]]
  root = "/home/you/projects/stranger"
  origin = "gitlab.com/someone/stranger"
  ```

- `pin-toolkit state prune` removes every remembered answer that the global
  file already holds, and writes nothing when none is held. It prints one line
  per removal, then the count:

  ```text
  removed always: gitlab.example.com/group/app at /home/you/projects/app
  removed never: gitlab.com/someone/stranger at /home/you/projects/stranger
  2 of 2 remembered answers removed; 0 remain in /home/you/.local/state/pin-toolkit/remote-reads.toml
  ```

  When every answer goes, the file is removed.

`state export` and `state prune` exit `2` in CI (`the remote-read state is not
used in CI`) and never touch the global file. A state file that does not parse
is an error for both; it is not changed.

In CI the default global config file is not read unless it is named (see
[Global config file](#global-config-file)).

### Guards, and what weakens them

- The supply-chain guards are on by default: a moved git version tag is
  blocked (a moved image warns; see [Moved tags](#moved-tags)), and the
  release-age guard is off until `pin.min-age-days` is above `0`
  ([Release age guard](#release-age-guard)).
- Environment variables reach every job of a CI pipeline. A run names on
  stderr each environment variable or flag that sets a guard key (class P,
  and `pin.release-age-releases`) weaker than the defaults and the config
  files do — the key and the
  variable or flag, never the value — e.g.
  `pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT weakens moved-tags.git-exact below the defaults and config files`;
  `--accept-moved` is named the same way, for that run (see
  [Interactions](#interactions)). A value from a config file is not named;
  `config show --origin` shows where each value came from.
- `PIN_TOOLKIT_CONFIG`, `--config` and `--no-config` replace the repository
  file, guard settings included. When one of them bypasses an existing
  `.pin-toolkit.toml` at a project root, a run says so once per file on
  stderr: the
  variable or flag that chose (`--no-config`, else `--config`, else the
  variable), the file, and the guard keys for which the replacement (or no
  file) is weaker than that file, names only, e.g.
  `pin-toolkit: warning: PIN_TOOLKIT_CONFIG bypasses .pin-toolkit.toml and weakens pin.min-age-days`.
  `--config` or the variable naming that same file bypasses nothing; a
  committed file that does not parse adds no keys.
- `strict-resolution` (default on) makes a pipeline whose include glob
  matches no file unresolvable, because the tool cannot tell a typo from
  GitLab's reading (it includes nothing). Turning it off (`--no-strict-resolution`,
  `PIN_TOOLKIT_STRICT_RESOLUTION=false`) is named like the other guards. A
  `.pin-toolkit.toml` that decides it is off (`strict-resolution = false` or
  `plugins.gitlab-ci.strict-resolution = false`, with no higher layer
  setting either key) prints `pin-toolkit: warning: .pin-toolkit.toml: strict-resolution = false
  (repository config): an include glob that matches nothing includes nothing`
  (JSON `warnings[]`, class `config`, with the file). A value from the global
  file is not named.
- A repository file is committed and reviewed with the code, so it cannot
  bind a credential or set the primary host.
- `style = "off"` (in `[pin]`, in a rule or as `--pin off`) and the rules
  of [Pinning policy](#pinning-policy) are not keys of the environment and
  command-line check above: `--pin` sets only the style and the environment
  sets no rules. A nested project's rules are compared with the start
  project's (next item).
- Every [project](#projects) is pinned under its own repository file. A
  nested or vendored repository with weaker guards or rules than the one you
  started in is named on stderr (names only). On Unix, a config file that
  neither you nor root own is an error of that project (exit `2`) when it is
  outside a git repository or in a folder whose `.git` neither you nor root own.
- A pinned variable use with a trailing `# <tag>`
  (`image: reg/app:$TAG@sha256:…  # 3.20`, as
  [resolve anyway](#resolve-anyway) writes it) re-pins without the moved-tag
  guard when the comment names another tag than `TAG` and that tag still
  resolves to the pinned digest. The check proves that the comment's tag
  serves the digest today, not that the digest was taken for it. So a
  hand-written alias comment (`# 3.20` beside `TAG: "3.20.3"`) turns the
  moved-tag guard off for that use: when `3.20.3` moves and `3.20` does not,
  the next run re-pins it as a fresh pin. Write the comment as the tool does
  (the tag `TAG` holds), or none.

### Debug output

`--debug` (see [Debugging](#debugging---debug)) prints requests, retries and
the source of each credential on stderr. It never prints a secret, and
URLs are shown without user info or fragment, with query values outside a
fixed list of non-secret parameters redacted; hosts, paths and local file names
are printed.

### Fixed limits

Some bounds are not settings, on purpose:

- redirects: at most 10 hops, and a redirect from `https` to a non-`https`
  URL is refused (a hostile server cannot loop or downgrade);
- helper output: a credential helper's stdout is capped at 64 KiB and a
  server name at 1 KiB (untrusted text is parsed; a credential is under 1 KiB);
- YAML: the tab-retry budget is 64 MiB per file (a CPU and memory guard
  against hostile input);
- the maxima `limits.tag-list-pages` 100000, `limits.tag-list-mib` and
  `limits.response-mib` 4096, `limits.project-units` 100000000, and
  `concurrency` 256 (the bounds of the
  settings above);
- the Docker Hub API endpoints are fixed: a trust decision, not tuning.

## Debugging (--debug)

`--debug` (or `PIN_TOOLKIT_DEBUG=1`/`true`) prints one line per network
event on **stderr**, prefixed `pin-toolkit: debug: `. stdout (the human
or JSON report) and the exit code are the same with and without it. The
lines are printed as they happen, so a slow run shows where it waits;
lines of concurrent lookups interleave. Each line has its control, bidi
and invisible format characters replaced by `?`, so one event is always
one line.

| Line | Example |
|---|---|
| response | `http HEAD https://registry-1.docker.io/v2/library/alpine/manifests/3.20 -> 401 www-authenticate: Bearer realm="https://auth.docker.io/token",service="registry.docker.io",scope="repository:library/alpine:pull"` |
| network error | `http HEAD https://registry.example.com/v2/app/manifests/1 -> error: error sending request` |
| TLS error | `http HEAD https://registry.example.com/v2/app/manifests/1 -> error: error sending request: TLS: unknown certificate issuer` |
| TLS roots | `tls roots: 118 bundled + 1 from SSL_CERT_FILE /etc/ssl/corp.pem` (or `from the platform store (or the process SSL_CERT_FILE/SSL_CERT_DIR)` when neither variable is set: an empty or non-UTF-8 one is still read by the platform loader; `(2 unusable)` appended for skipped certificates) |
| unusable roots | `tls roots: /etc/ssl/corp.pem: missing` (or `unreadable`), `tls roots: SSL_CERT_FILE /etc/ssl/corp.pem: invalid PEM` |
| host CA file | `tls registry.example.com: ca-file /etc/ssl/corp.pem (1 certificate)` |
| retry | `retry registry-1.docker.io: 429, attempt 2/4 in 1.0s (retry-after)` |
| give up | `retry registry-1.docker.io: 429, giving up (Retry-After 3600s over the 30s cap)` |
| cooldown | `cooldown registry-1.docker.io: waiting 0.5s` |
| registry credentials | `creds ghcr.io/org/app: T2 $REGISTRY_AUTH_FILE /run/a.json auths["ghcr.io/org"]` |
| no registry credentials | `creds registry.example.com/app: none (searched: T1 env; T2 $REGISTRY_AUTH_FILE /run/a.json (missing); T3 /home/me/.docker/config.json (invalid JSON))` |
| credential helper | `helper docker-credential-pass for registry.example.com: not found on PATH (absolute directories only)` |
| unusable entry | `/home/me/.docker/config.json auths["registry.example.com"]: unusable entry` |
| GitLab credentials | `creds gitlab gitlab.example.com: CI_JOB_TOKEN (JOB-TOKEN)` |
| Helm repository credentials | `creds helm-repo charts.example.com: anonymous ([hosts] helm-repo binding, variable unset or empty)` |
| pinning decision | `policy .gitlab-ci.yml:2 gitlab-ci:image where=literal whose=- -> style=digest update=off major=off min-age-days=0 (defaults)` |

- A `policy` line is printed once per reference that reaches the pinning
  decision: the file as the report shows it and the line, the plugin and kind,
  `where` and `whose` (`-` when not computed), the `style`, whether `update`
  and `major` are on, `min-age-days`, and the rule that decided (`defaults`,
  or the rule's name such as `pin.rules[0] in repo`). It shows no secret and no absolute path.
- `--debug` is the `debug` level: it also prints the notes of `-v` (the
  project notes and the moved-tag notes). See
  [Verbosity and the summary](#verbosity-and-the-summary).

- An `http` line names the **request** URL, before any redirect, without
  user info or fragment; every query value except `service`, `scope`,
  `page_size`, `page`, `per_page`, `n`, `last`, `search`, `order_by` and
  `sort` is printed as `REDACTED`. A `www-authenticate` value has control, bidi and
  invisible format characters replaced by `?`, the query values of its
  `realm` URL redacted by the same rule (`realm="…/token?account=REDACTED"`),
  and is cut at 512 bytes. When the value repeats a credential sent with the
  request (the password or token, not a user name), as sent or once decoded,
  the whole value is printed as `REDACTED`. A network error after a followed redirect
  ends with ` (at <URL>)`, the hop that failed, redacted the same way:
  a TLS reason there is about that host's certificate (and `ca-file`),
  not the request host's.
- The host of `retry` and `cooldown` lines is the request URL's host,
  with the port when the URL names one.
- A `creds` line is printed once per (host, repository), after the
  registry asked for credentials: the tier, the file and the step of
  [Per-host logins](#per-host-logins). A file that could not be used is
  named with a fixed word: `missing`, `unreadable` or `invalid JSON`. For a
  chart repository the line is printed when its `index.yaml` is read.
- **Never printed:** request headers (`Authorization`, `PRIVATE-TOKEN`,
  `JOB-TOKEN`), request and response bodies (token responses, the
  refresh-token form), credential values, credential-helper output, and
  the text of file or JSON errors.

### Rate limits

Every HTTP request (registry, token endpoint, Docker Hub API, GitLab
API, chart repository) is retried on `429 Too Many Requests` and `503 Service
Unavailable`; other statuses and network errors are not retried.

- At most 4 attempts (1 + 3 retries).
- A `Retry-After` header (seconds or an HTTP date) is honoured up to
  30 s; a longer one (Docker Hub's hourly pull limit) gives up at once.
- Without `Retry-After` the waits back off: 0.5–1 s, then 1–2 s, then
  2–4 s (random jitter).
- One request waits at most 60 s in total.
- After a scheduled retry, other requests to the same host and port wait
  out the same pause (a `cooldown` line); `auth.docker.io` and
  `registry-1.docker.io` count separately. Giving up sets no cooldown.
- When the retries run out, the final response is reported with the
  usual message (`…429 Too Many Requests at /v2/…`,
  `gitlab api: rate limited (429), retry later`, …).
- Worst case for one request: 60 s of waits plus 4 × the 30 s request
  timeout. Up to `--concurrency` lookups per plugin pass (default: [Settings reference](#settings-reference)) run at
  once; for a registry with a strict limit, lower it
  (`--concurrency 1`).

## Plugin: gitlab-ci

### Tag updates (`--update`)

For every image reference (any registry host), the tag list is fetched
from its registry and the tag is bumped to the **highest stable tag
compatible with the current one** (docker versioning: pre-release/beta/nightly tags are
ignored). Compatibility means the same dash-suffix (e.g. `-alpine`) and the same
number of release components (`3.20` ↔ `3.24`, `24.04` ↔ `26.04`; `24` is
not compatible with `24.0`). By default the major must not change;
`--update-major` lifts that restriction. The bumped tag is then pinned as
`repo:new-tag@sha256:<digest>` in the same rewrite.

A reference is never bumped (digest/SHA re-pin only) when:

- its tag is not semver-parseable (`latest`, `main`, `stable`, `rolling`),
- it has no tag (treated as `latest`),
- it is already pinned — an existing `@sha256:<old>` is only re-pinned to
  the digest of the tag it carries; when that digest has changed, the
  [moved-tag guard](#moved-tags) decides how.

If the tag list cannot be fetched, the reference is reported as
`unresolved (tag list: <reason>)`, the tool exits `1`, and all other
references in the file are still written. The registry tag list is capped
like the GitLab one: more than 1000 pages (`tag list: more than 1000 pages (limits.tag-list-pages)`), a
`Link` that repeats an already requested URL (`tag list: paging loop at <url>`),
a body over 32 MiB (`tag list: response larger than 32 MiB (limits.response-mib)`), or a list over
64 MiB in total (`tag list: larger than 64 MiB in total (limits.tag-list-mib)`) is an error, never a
truncated list: registries that list oldest first would hide the newest tags,
and Renovate reads up to 1000 pages for such hosts. The three caps are
`limits.tag-list-pages`, `limits.tag-list-mib` and
`limits.response-mib` (defaults: [Settings reference](#settings-reference)), set with `--tag-list-pages`, `--tag-list-mib`,
`--response-mib` or the matching `PIN_TOOLKIT_*` variables; the message names
the cap that was hit. Artifactory virtual repositories (RTFACT-18971) can send a
`Link` that drops the repo-key path; the next page is then requested on the path
we asked, with that link's `last` (and `n`), and every other link is followed as
written. The response default is 32 MiB because some registries
(gcr.io, `*.pkg.dev`, registry.k8s.io, mcr.microsoft.com) ignore `n` and send the
whole tag list in one response: gcr.io/distroless/static alone is about 10 MB. A repository file cannot raise them.

**Components and includes (since M4b-2).** `--update` also bumps
[components and classic includes](#components--includes). The tag list is
the GitLab tag list of the component's project (on the component's host)
or of the include's `project` (on the primary GitLab host), all pages. The
same versioning and `--update-major` rule as for images picks the new tag;
its commit SHA is written together with the new version comment:

```yaml
component: gitlab.com/acme/widget@1.0.0
# → with --update (tags 1.0.0, 1.2.0, 2.0.0)
component: gitlab.com/acme/widget@<sha of 1.2.0>  # 1.2.0
```

Unlike images, **pinned refs with a version comment are bumped too**
(`…@<sha>  # 1.0.0` → `…@<new sha>  # 1.2.0`, the comment item replaced):
Renovate does not read these forms, so pin-toolkit is their only updater.
Not bumped: branches (`@main`, `ref: main` — re-pinned to the branch
head), catalog-managed versions (`~latest`, `1.0`), and SHAs without a
version comment (left as they are). A failing tag list is
`unresolved (tag list: <reason>)`, as for images; so is a list of more
more than 1000 pages (`more than 1000 pages (limits.tag-list-pages)`) or over
64 MiB in total (`tag list: larger than 64 MiB in total (limits.tag-list-mib)`),
for the same reason as for images; a body over 32 MiB reads
`gitlab api: response larger than 32 MiB (limits.response-mib)`. The three
caps are the `[limits]` keys of the global config (see
[Configuration](#configuration)). A GitLab
answer whose commit id is not a 40-hex SHA is never written:
`unresolved (gitlab api: malformed response)`.

#### Differences from the old pipeline

Two deliberate divergences from `pin-ci-images.sh` (renovate + crane):

- **Same major by default.** Renovate bumps to the newest tag of any major;
  pin-toolkit keeps the current major unless `--update-major` is given.
- **Release-age guard is opt-in.** Renovate's config sets
  `minimumReleaseAge: 14d`; by default pin-toolkit has no such guard and will
  pick a just-published stable tag — `--min-age-days 14` restores parity
  (see [Release age guard](#release-age-guard)). With the
  guard off, the M2 oracle accepts a tag divergence from the old pipeline
  only as a versioning-policy difference (both tags crane-verified; e.g.
  renovate's `ubuntu` versioning treats odd-minor interludes as unstable).

### Release age guard

`--min-age-days <N>` (default `0` = off) makes `--update` wait for newly
published tags: a bump candidate must have been pushed at least N days
before the run, per its Docker Hub push timestamp (`tag_last_pushed`,
fallback `last_updated`) for images, or its GitLab tag creation date for
components and includes, or the `created` date in `index.yaml` for chart
dependencies.

- **Default off.** Without the flag, pin/update behaviour is unchanged —
  the newest stable tag is picked even if it was pushed minutes ago.
- **Images: Docker Hub refs only.** Image timestamps exist only for
  `docker.io` references (including the no-slash default).
- **Components and includes: GitLab dates.** A candidate tag's date is,
  in this order:
  1. **with a release** of that tag (GitLab Releases API, since M4b-3,
     `pin.release-age-releases`, default on): the later of the tag's
     `created_at` and the release date; the release date is the later of
     the release's `created_at` (set by the server) and its `released_at`
     (set by the user: backdated for a "historical" release, in the future
     for an "upcoming" one). The later date wins so that neither a
     backdated tag nor a backdated release passes the guard;
  2. **else** the tag's `created_at` (since M4b-2; annotated tags only —
     it is the tagger date, which the tag's author sets);
  3. **else**, with `pin.release-age-undated = "commit-date"` (opt-in), the
     date of the tag's commit (`committed_date` from the tag list, no
     extra request; set by the commit's author, hence opt-in);
  4. **else** the age is unknown and follows `pin.release-age-unknown` below
     (`allow`, the default: eligible; `block`: not eligible, and when the
     newest candidate is such a tag and nothing older qualifies, the
     reference is
     `skipped (release age unknown (<host>; pin.release-age-unknown = block))`).
- **The release list** (`GET /projects/:id/releases`, all pages, the same
  `[limits]` caps as the tag list) is requested only with `--update`,
  `--min-age-days` > 0 and `pin.release-age-releases = true`, and only for a
  reference with a newer candidate (one already at its newest tag never
  asks, so a 403 cannot fail it), once per project and run, on the same host, with the same client and token as the tag
  list. No URL found in a release is ever requested. A 404 means no
  release dates; a 403 is
  `unresolved (releases: not readable (403) — the token needs read access to releases, or set pin.release-age-releases = false)`;
  any other failure is `unresolved (releases: …)`, exit `1`. Turn it off
  with `[pin] release-age-releases = false` or
  `PIN_TOOLKIT_RELEASE_AGE_RELEASES=false`. An annotated tag without a
  release is still dated by its tagger date alone. Turning it off weakens
  the guard (a backdated annotated tag passes, and under the default
  `pin.release-age-unknown = "allow"` and `pin.release-age-undated =
  "unknown"` a lightweight tag passes undated), so the variable is named on
  stderr when it turns off what the defaults and files turn on and
  `pin.min-age-days` is above `0` (see [Interactions](#interactions)).
- **Other image hosts: `pin.release-age-unknown`.** Their age is unknown. With
  `allow` (the default) they update as without the guard. With `block`
  (`[pin] release-age-unknown = "block"` or `PIN_TOOLKIT_RELEASE_AGE_UNKNOWN=block`)
  and `N > 0`, a reference with an update candidate is left untouched:
  `skipped (release age unknown (<host>; pin.release-age-unknown = block))`.
  Without a candidate it is pinned as usual.
- **Helm charts: always `pin.release-age-unknown`.** Chart tags carry no
  dates, also on Docker Hub (`oci://registry-1.docker.io/…`), so the
  Hub rule does not apply to them. With the default `allow` they update as
  without the guard, so `--min-age-days` gives them no cooldown. With
  `block` (`[pin] release-age-unknown = "block"`) and `N > 0`, a chart with
  an update candidate is `skipped (release age unknown (<host>; pin.release-age-unknown = block))`.
- **Recommended: `14`.** The old pipeline (`pin-ci-images.sh`, renovate)
  sets `minimumReleaseAge: 14d` in its config — but that rule is scoped to
  `matchUpdateTypes: ['pinDigest','digest']`, so it did not apply to tag
  bumps (proven in the oracle run log); `--min-age-days 14` gates bumps
  too, matching renovate's documented intent.
- **No timestamp = excluded.** A tag missing from the Hub timestamp map
  (neither `tag_last_pushed` nor `last_updated`) is treated as NOT old
  enough (conservative; parity with renovate's `timestamp-required`).
- **No eligible candidate → skip.** When bump candidates exist but none is
  old enough, the reference is left byte-identical and reported as
  `skipped (release age: no candidate ≥ N d)`, exit `0`.
- **Hub API failures are loud.** A 404 repo yields an empty timestamp map
  (→ the skip above); other Hub errors (network, 429, malformed page) make
  the reference `unresolved (hub api: …)`, exit `1`.

### Moved tags

A pinned reference has **moved** when the version it carries now
resolves to another id: an image `alpine:3.20.1@sha256:<old>` whose tag
now has another digest, or a component/include SHA whose version comment
(`…@<sha>  # 1.2.3`, `ref: <sha>  # main`) now names another commit.
Since M4b-3 such a reference is never re-pinned without a record (a
floating move is re-pinned quietly: a `tag moved: …` reason in `--json`,
a note with `-v`). A move is classed, and the class gives the action:

- **`exact`**: a full version, at least three numeric parts after an
  optional `v`/`V` or a letters-only prefix ending in `-`/`_`: `1.2.3`,
  `v1.2.3`, `V1.2.3`, `1.2.3-alpine`, `20.04.1`, `release-1.2.3`. Such a
  tag should never move.
- **`floating`**: everything else, tags that move by design: partial
  versions (`3.20`, `v1`, `v1.2`), other tags (`latest`, `stable`), an
  image without a tag, branches (`main`). `1.2.3+build` is floating too.

| Action | Row | Written | stderr |
|---|---|---|---|
| `block` | `unresolved (tag moved: V was O, now N — possible supply-chain attack; verify it, then re-run with --accept-moved)` | nothing (exit `1`) | — |
| `warn` | `pinned (tag moved: V was O, now N; re-pinned (SOURCE))` | the new id, as any re-pin | `pin-toolkit: warning: {file}:{line}: {reason}` |
| `quiet` | `pinned` (the reason only in JSON) | the new id | with `-v`: `pin-toolkit: note: {file}:{line}: {reason}` |

`V` is the version (`latest` for an image without a tag); `O` and `N`
are the old and new ids, shortened to 12 hex digits (`sha256:` kept).
`SOURCE` names what decided: `moved-tags.image-exact = warn`,
`moved-tags.floating = quiet`, `moved-tags.rules[0]` or `--accept-moved`.

**Defaults** (one constant each in `pin_core::moved`):

| Class | Components, includes | Images |
|---|---|---|
| `exact` | `block` | `warn` |
| `floating` | `quiet` | `quiet` |

Why: a moved git version tag is how the tj-actions/changed-files attack
(March 2025) reached its users, so it stops the run until a human has
looked. Docker images are rebuilt under the same exact tag (base-image
fixes; Renovate treats it as a plain digest update), so an image warns.

**Settings** (repository file, env, CLI; not the global file):

```toml
[moved-tags]
git-exact = "block"     # = PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT
image-exact = "warn"    # = PIN_TOOLKIT_MOVED_TAGS_IMAGE_EXACT
floating = "quiet"      # = PIN_TOOLKIT_MOVED_TAGS_FLOATING
rules = [
  { match = '^docker\.io/library/', action = "quiet" },   # Docker official images rebuild
  { match = '^gitlab\.com/my-group/', action = "warn" },
]
```

- **Rules** are checked in order; the first whose regex matches anywhere
  in the full reference (anchor it with `^`/`$`) beats the class setting.
  The full reference is, for images, `{host}/{repository}:{tag}` with
  Docker Hub written `docker.io` and official images `library/…`
  (`alpine` → `docker.io/library/alpine:latest`); for components
  `{host}/{project}/{name}@{version}`; for includes
  `{primary host}/{project}@{ref}`. The host part (before the first
  `/`) is matched lowercased, whatever the file's spelling, so
  `GitLab.com/…` cannot slip past a rule; write rules with lowercase
  hosts (path, name and tag are matched as written; D99). An invalid
  regex exits `2`:
  ``pin-toolkit: .pin-toolkit.toml: moved-tags.rules[0].match: invalid regex: unclosed group``
  (the reason is the regex library's, e.g. a pattern over its size limit).
- **`--accept-moved`** turns `block` into `warn` for this run: after
  verifying a move, `pin-toolkit --accept-moved` re-pins it (row source
  `--accept-moved`, one warning each). It has no environment variable:
  set in CI, it would switch the guard off for every pipeline.
- **Weakening is named.** The env variables (below) and `--accept-moved`
  can weaken the guard; the env variables do it for every pipeline that
  sees them. Each env value weaker than what the defaults and the
  repository file give (`block` > `warn` > `quiet`) and `--accept-moved`
  print one warning first on stderr (never on stdout or in JSON), naming
  the variable or flag and the key, not the value:
  `pin-toolkit: warning: PIN_TOOLKIT_MOVED_TAGS_GIT_EXACT weakens moved-tags.git-exact below the defaults and config files`,
  `pin-toolkit: warning: --accept-moved weakens moved-tags.accept below the defaults and config files`.
  The repository file is reviewed with the code and prints nothing;
  `pin-toolkit config show --origin` shows where each value came from.
- **`-v`/`--verbose`** (or `PIN_TOOLKIT_VERBOSITY=verbose`) prints the
  notes (quiet moves, project and trust notes) and every site of the summary.
  See [Verbosity and the summary](#verbosity-and-the-summary).
  stdout never depends on `-v`.
- **JSON**: every moved reason starts with `tag moved: `, whatever the
  action, so a consumer finds every move in `reason`.
- **Exit codes**: `block` is `unresolved`, exit `1` (also with
  `--check`); `warn`/`quiet` are `pinned`, exit `0` (`--check`: `1`, as
  for any re-pin).
- **`--update`**: pinned images are never bumped, so the action applies.
  A component or include whose tag has moved is bumped only as far as
  the action allows:

  | Action | `--update` row | Written |
  |---|---|---|
  | `block` | the `block` row above, `unresolved (tag moved: … — possible supply-chain attack; …)`, exit `1` | nothing |
  | `block` with `--accept-moved`, or `warn` | `updated (tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43; updated to 1.2.0)` + a warning | the new tag's SHA and version |
  | `quiet` | `updated` (the reason in JSON, a `-v` note) | the new tag's SHA and version |

  A blocked move blocks the bump too: in the tj-actions attack every tag,
  the newer ones included, pointed at the attacker's commit, and a new
  tag can carry a forged date that `--min-age-days` trusts. Verify the
  move, then re-run with `--update --accept-moved`.
  When the [release age guard](#release-age-guard) keeps no candidate,
  the action applies instead of `skipped (release age …)`.

```console
$ pin-toolkit
.gitlab-ci.yml:2  gitlab-ci:image  pinned (tag moved: 3.20.1 was sha256:000000000000, now sha256:988c95f23779; re-pinned (moved-tags.image-exact = warn))  alpine:3.20.1@sha256:0000… -> alpine:3.20.1@sha256:988c…  # alpine:3.20.1@sha256:0000…
.gitlab-ci.yml:7  gitlab-ci:component  unresolved (tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43 — possible supply-chain attack; verify it, then re-run with --accept-moved)  gitlab.com/g/p/c@e3262fdd… -> -  # gitlab.com/g/p/c@e3262fdd…
pinned: 1, ok: 0, updated: 0, skipped: 0, unresolved: 1
pin-toolkit: warning: .gitlab-ci.yml:2: tag moved: 3.20.1 was sha256:000000000000, now sha256:988c95f23779; re-pinned (moved-tags.image-exact = warn)
```

### Resolve anyway

Resolve anyway pins a variable's uses where they are written, not where the
variable is defined. Every case is off until a repository's
`.pin-toolkit.toml` turns it on. No environment variable and no flag sets
it. The cases and the written form are in [CI variables](#ci-variables).

```toml
[pin.resolve-anyway]
different-artifacts = false                  # case A
different-artifacts-match = "SVC_VERSION"    # anchored: the whole name must match
other-readers = false                       # case B
other-readers-match = ""                     # empty: matches no name
outside-run = false                         # case C
outside-run-match = ""
followed-definition = false                 # case D: a definition in a followed file
followed-definition-match = ""
unseen-include = false                      # case E: an include that is not read
unseen-include-match = ""

[moved-tags]
rules = [
  { match = '^docker\.io/library/', action = "quiet" },  # unanchored: a search in the reference
]
```

- **`-match` is anchored.** It is a case-sensitive regex over a whole
  variable name: `^(?:<regex>)$`. `TAG` does not match `IMAGE_TAG`. The
  moved-tags `match` is different: an unanchored search over the full
  reference, so it needs `^` and `$` to anchor itself.
- **Keys.** Each case has a switch (`<case>`) and a regex (`<case>-match`),
  ten keys in all. `true` turns a case on for every name. A regex turns it on
  for the names it matches.
- **Where.** Only the repository file sets these keys. A global config
  does not. Group files do not set them yet.
- **Case D and E.** Case D pins a use of a variable defined in a followed
  file (see Behaviour changes (V1e-1c)). Case E
  pins a use whose only failure is an include that is not read, and every
  variable it reads matches. Case E trusts that the unread include does not
  redefine the matched names. The same trust covers job-level `variables:`,
  a later include and `workflow:rules:variables`: a matched name set there
  can make the pin wrong. Turning E off again leaves its pins unchecked;
  remove them by hand.
- **Left as is.** A bad regex exits `2` and names the key, not the pattern.
  The tool cannot see a value that CI/CD settings, a trigger or a dotenv file
  sets at run time, so a pin can keep an old digest. A case-B pin pulls the
  pinned digest, not a new image pushed under the same tag.
- **Accepted residual.** A hand-written `# <tag>` comment on such a pin can be
  read as the recorded tag, so a later bump may re-pin from it without the
  moved-tag guard.

### Components & includes

The same run resolves and pins:

- **component references** — a top-level (unindented)
  `component: <host>/<group…/project>/<name>@<version>` line. The version
  is resolved to a commit SHA (tag first, then branch) and rewritten as
  `@<40-hex sha>`, with the original version kept as a trailing comment:

  ```yaml
  component: gitlab.com/acme/widget@1.0.0
  # →
  component: gitlab.com/acme/widget@0d7a3b1c2e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b  # 1.0.0
  ```

  The same form under `include:` is pinned too (GitLab's component include,
  since G1): a `component:` key of a top-level `include:` item, as a block
  list item, a single mapping or a flow item. Only the value token is
  rewritten; `inputs:` and the other keys stay byte-identical:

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

- **classic includes with an explicit `ref`** — a top-level `include:`
  mapping (block or flow, any key order) carrying both `project` and
  `ref`. The ref is resolved on the primary GitLab host to a commit SHA
  and replaced, with the original ref kept as a trailing comment:

  ```yaml
  include:
    project: gitlab-org/example
    ref: v1.2.3
  # →
  include:
    project: gitlab-org/example
    ref: 0d7a3b1c2e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b  # v1.2.3
  ```

  In a flow include the comment goes **after the closing bracket** (a
  `#` inside `{ … }` would end the flow mapping):

  ```yaml
  include: { project: gitlab-org/example, ref: main }
  # →
  include: { project: gitlab-org/example, ref: 0d7a3b1c2e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b }  # main
  ```

  Several refs pinned on one line (e.g. a flow `include:` sequence) get
  **one** trailing comment with the originals in source order:
  `include: [{…, ref: <sha>}, {…, ref: <sha>}]  # main, dev` (fixed in
  M5c, R1; before: one comment per ref in reverse order).

  CRLF files: the trailing comment goes before `\r\n` on every line (fixed
  in M5c, R2; before: inside `\r\n` on line 1, dropped on later lines).

  Discovery reads the YAML structure (M5c-y): anchored values (`&a`,
  `!!str`) are pinned at their definition; aliases (`*a`), merge keys
  (`<<:`) and `!reference [...]` are not targets. CRLF files, children of
  anchored keys (`.base: &base`) and a first key after a BOM are
  discovered (R7, R8, R9; before: missed or
  `skipped (unparseable reference)`). Also fixed (R10): flow
  `image: { name: x }` is pinned (before: the whole flow text was an
  unparseable target), `services: [a:1, {name: b:1, alias: x}]` and
  multi-line flow includes are found, and a value followed by
  `\t# comment` no longer includes the comment.

  A line that already has a trailing comment gets the version comment
  appended after it (since M4b-2): `component: …@1.0.0  # keep this note`
  becomes `component: …@<sha>  # keep this note  # 1.0.0`. The last
  comment segment is the version comment.

  **Re-pin and `--check`** (since M4b-2). A pinned SHA whose line ends in
  one version comment (`…@<sha>  # 1.0.0`, `ref: <sha>  # main`) is
  re-resolved on every run. When the tag or branch has moved, the
  [moved-tag guard](#moved-tags) decides (since M4b-3): an exact version
  tag (`# 1.0.0`, `# v1.2.3`) blocks by default —
  `unresolved (tag moved: …)`, nothing written; a branch or floating tag
  (`# main`, `# v1`) is re-pinned quietly (`pinned`, the comment kept).
  Either way `--check` exits `1` — it verifies that comment and SHA agree. Not verified (left `ok`, no
  request): a SHA without a comment, a prose comment (`# keep this note`),
  a list (`# main, dev`), a SHA, `$…` or catalog-managed comment, and lines
  with several targets (components, includes or images). A stray one-word comment (`# TODO`) is
  read as a version and fails loud, saying why:
  `unresolved (g/p:TODO not found (no tag or branch) — the comment "# TODO" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line)`.

#### What gets skipped

Skipped targets are left untouched and keep the exit code `0`:

- **host not enabled** — a component reference whose host is neither the
  primary GitLab host nor listed in `plugins.gitlab-ci.gitlab-hosts`:
  `skipped (host not enabled: <host>)`. A classic include's `project` is a
  project path on the primary host, so includes are always eligible.
- **catalog-managed versions** — component versions that GitLab's CI/CD
  Catalog resolves at pipeline time and that have no tag/branch to pin
  against: versions starting with `~` (e.g. `~latest`), containing a
  `.x` wildcard (e.g. `1.0.x`), or a **partial** numeric version (all
  digits, fewer than 3 dot-separated components: `1`, `1.0`):
  `skipped (catalog-managed version)`. **Full versions resolve as tags** —
  including full numeric semvers like `1.0.0`; if no such tag (or branch)
  exists the reference is `unresolved` (fail loud). Documented edges:
  `2024` (one numeric component) is catalog-managed; `1.2.3.4` is treated
  as a tag name.
- **templated host** — a component whose host is a CI variable, in either
  form: `component: $CI_SERVER_FQDN/…` (GitLab's documented form for the
  instance's own components), or the include item
  `- component: $CI_SERVER_HOST/…`. Where the [variable pass](#ci-variables)
  runs, this is pinned at the use site (or skipped with the pass's reason).
  Only where the pass does not run (off Unix) it is
  `skipped (templated host)`; no client is built and no request is sent.
- **templated references** — a value with a `$`, e.g. `ref: ${CI_REF}`, or a
  component with a literal host and a `$` in its path or version
  (`gitlab.com/g/p/c@$[[ inputs.version ]]`). The variable pass gives each its
  own reason, for example `skipped ($CI_REF is set at run time)` and
  `skipped ($[[ inputs.version ]] interpolation (step 2))`
  ([CI variables](#ci-variables), Why a reference is skipped). Only off
  Unix is it `skipped (templated reference)`. No request is sent.
- **unparseable references** — an image value that does not parse as an
  image reference (e.g. `%REGISTRY%/app:1`), or a component with no
  `@`, too few path segments, or an empty version:
  `skipped (unparseable reference)`. A CI variable reference such as
  `$CI_REGISTRY_IMAGE:1` is read first: it is pinned when its value is known
  (`$CI_REGISTRY_IMAGE` is, for example, on gitlab.com), and otherwise skipped
  with the reason the value is unknown (`$CI_REGISTRY_IMAGE cannot be computed
  here (own registry path unknown (…))`); `unparseable reference` is then
  only the answer for a composed value that is not an image.
- **escaped characters** — a double-quoted image value with a `\` escape
  (`image: "nginx\x3a1.25"`) is never rewritten, since the edit works on the
  bytes as written and the decision on the decoded value:
  `skipped (escaped characters)`. No request is sent.
- **block scalars** — a `|` / `>` value at an image, component or include
  path is never rewritten: `skipped (block scalar)`.
- **multi-line scalars** — a quoted or plain value continued on the next
  line is never rewritten: `skipped (multi-line scalar)`.
- **no safe place for a comment** — the `# ref` comment of a pinned
  component or include would land inside another multi-line scalar of the
  same flow mapping (a flow include whose `file:` value continues on the
  next line): nothing is written for it,
  `skipped (no safe place for comment)`.
- **stale pins** — when a refused edit (`edit site has escapes`,
  `no safe place for comment`, a use in a context file) would have replaced a
  held digest whose recorded tag moved on, the row is not a skip but
  `unresolved (stale pin sha256:<12 hex> kept: <reason>)`, exit `1`; see
  Behaviour changes (V1d) above.
- **release age** — see [Release age guard](#release-age-guard).

On a flow line with several includes where only some are pinned, the
combined `# …` comment lists only the pinned refs; a later run that pins
the rest appends a second comment for them (`# main  # dev`).

Never targets at all (not even reported): include mappings with
`project` but no `ref` (bare `{project}`); include items that are plain
local templates (`"local-template.yml"`), `remote:` URLs, or `template:`
names; a `component:` below an `inputs:` key; job-level and `trigger:`
includes (`job: include:`, `job: trigger: include:`); indented (job-level)
`component:` / `include:`.

#### GitLab hosts and auth

- **Primary host:** `--gitlab-host` > `PIN_TOOLKIT_GITLAB_HOST` >
  `gitlab-host` in the [global config file](#global-config-file) >
  `GITLAB_URI` > `CI_SERVER_HOST` > `gitlab.com`. Includes resolve there.
  A repository config cannot set it. In a CI job (`CI_SERVER_HOST` set)
  the global file's `gitlab-host` is ignored, so no file moves the job's
  `GITLAB_TOKEN` away from the CI instance; when it differs from the
  host that wins, a warning names both hosts.
- **`GITLAB_URI`:** a URL for the primary host; the scheme (any case) is
  optional and the value is reduced to `host[:port]`
  (`https://gitlab.example.com` → `gitlab.example.com`). A value with
  credentials (`user@host`) is rejected (``GITLAB_URI: a GitLab URL must
  not contain credentials``); an invalid value exits `2` before any
  request, even when `--gitlab-host` is also given (``GITLAB_URI: invalid GitLab host (expected [https://]name[:port][/path])``); like `CI_SERVER_HOST` it never carries
  `CI_JOB_TOKEN`; and like it, a URL under a relative URL root
  (`https://ex.com/gitlab`) makes `ex.com` the primary.
- **Resolved hosts:** the primary plus the `plugins.gitlab-ci.gitlab-hosts`
  of the [project](#projects) the file belongs to (each project its own);
  components (either form) on other hosts are
  `skipped (host not enabled: …)`.
  `CI_SERVER_HOST` is not added implicitly when it is not the primary.
- **`GITLAB_TOKEN`** is sent as `PRIVATE-TOKEN` to the primary host only.
  Without the global file's `gitlab-host` (`--no-config`, or no global
  file: another `HOME`, `sudo`, a container) the primary host, and with
  it `GITLAB_TOKEN`, falls back to `GITLAB_URI`, `CI_SERVER_HOST` or
  `gitlab.com`; when the token is not for gitlab.com, set
  `PIN_TOOLKIT_GITLAB_HOST` where you set the token.
- **`CI_JOB_TOKEN`** is sent as `JOB-TOKEN` to `CI_SERVER_HOST` only —
  never to gitlab.com or another host. When both tokens apply to the same
  host, `GITLAB_TOKEN` wins. With the job token, branch resolution uses
  the list endpoint `GET /projects/:id/repository/branches?search=<name>`
  plus an exact-name match (the single-branch endpoint is not in the
  job-token allowlist); PAT/anonymous use the single-branch endpoint.
- Every other host is resolved **anonymously** (public projects work),
  unless the [global config file](#global-config-file) binds it:
  `[hosts.<host>]` with `kind = "gitlab"` and `token-env = "ENV"` sends
  the value of the named variable as `PRIVATE-TOKEN` to that host (a
  binding whose variable is unset or empty grants nothing; the job-scoped
  CI secrets `CI_JOB_TOKEN`, `CI_REGISTRY_PASSWORD`,
  `CI_DEPENDENCY_PROXY_PASSWORD` and `CI_DEPLOY_PASSWORD` cannot be
  bound, exit `2`). A
  binding grants a credential, not a lookup — the host still must be the
  primary or in `gitlab-hosts` to be resolved. Environment tokens win
  over bindings (`GITLAB_TOKEN` to the primary, `CI_JOB_TOKEN` to
  `CI_SERVER_HOST` only).
- A host value (`--gitlab-host`, `PIN_TOOLKIT_GITLAB_HOST`, `gitlab-hosts`
  entries, and a non-empty `CI_SERVER_HOST`) must be a plain host with an
  optional port: dot-separated labels of letters, digits and `-` (no empty
  label, no label starting or ending with `-`), then optionally `:port`
  with port 1–65535. Anything else (a URL, `user@host`, a path) exits `2`
  before any request: ``--gitlab-host: invalid GitLab host (expected name[:port])``,
  ``plugins.gitlab-ci.gitlab-hosts[0]: invalid GitLab host (expected name[:port])``,
  ``CI_SERVER_HOST: invalid GitLab host (expected name[:port])`` (no fallback to
  `gitlab.com`).
- Host names are matched **ASCII-case-insensitively** wherever they pick
  a credential or decide trust (`[hosts]` keys, the primary-host sources,
  `CI_SERVER_HOST`, `gitlab-hosts`, component hosts, `auths`/`credHelpers`
  keys, moved-tag rules; two `[hosts]` keys that differ only in case
  exit `2`), while files keep their spelling (D99).

Resolution failures are reported per reference and never abort the run —
other targets in the file are still written:

- no tag and no branch for the ref:
  `unresolved (<project>:<ref> not found (no tag or branch))`
- `401`/`403`:
  `unresolved (gitlab api: <status> unauthorized (check GITLAB_TOKEN/CI_JOB_TOKEN))`
- `429`: `unresolved (gitlab api: rate limited (429), retry later)` —
  after the retries in [Rate limits](#rate-limits); run again later
- other API/network failures: `unresolved (gitlab api: …)`
- a failed lookup on a host that has **no credential** — not the
  primary with `GITLAB_TOKEN`, not `CI_SERVER_HOST` with `CI_JOB_TOKEN`,
  and no non-empty `[hosts]` binding — for **any** error (this replaces
  the `gitlab api: …` reasons above, including `429` and network
  failures):
  `unresolved (gitlab.example.com: not trusted for credentials — bind it
  in /home/user/.config/pin-toolkit/config.toml)`; that path is
  `$XDG_CONFIG_HOME/pin-toolkit/config.toml` when set, else
  `$HOME/.config/pin-toolkit/config.toml` (or `~/.config/…` when neither
  variable is set to an absolute path)

### Project sources

`[plugins.gitlab-ci.sources]` says where a run reads a project's included files
from, instead of the GitLab API of the primary host:

```toml
[plugins.gitlab-ci.sources]
"teama/ci-lib" = "https://gitlab.example.com/teama/ci-lib"
```

The global file and trusted group files may also name a local checkout:

```toml
[plugins.gitlab-ci.sources]
"teama/ci-lib" = "~/projects/ci-lib"
```

- **Key.** The project path, compared case-insensitively.
- **Value.** An `https` URL, `host[:port]/project/path`, with no credentials,
  query, fragment or `.git` suffix. Or a local path (absolute, `~/…`, or
  relative to the folder of the file that sets it, as you name it): accepted in
  the global file and in trusted group files; in any other repository file it is
  a config error (exit `2`).
- **Layers.** The repository's `.pin-toolkit.toml` and the global config can
  each name a project. An include written in the repository's own files uses the
  repository's entry if it has one, else the global one. An include written
  inside a followed file uses the global entry only, so a repository cannot
  point another project's nested includes at a host of its choice.
- **Order.** The `sources` entry, then checkouts of this run, then checkouts in
  listed folders, then the GitLab API (with `api-includes`). With
  `check-upstream`, a checkout's file at a branch is asked of GitLab first
  (see [Remote reads](#remote-reads)). A URL entry that is
  used wins over local checkouts. An entry that is not used (the switch is off,
  the host is not allowed, the project is outside the host's
  `remote-read-paths`, a `3xx`) is passed over: the include goes to the next
  source, with a `-v` note (see Behaviour changes (V1e-1b)).
  A host that is not enabled is not read at all: the include fails with a
  warning and no request, and no other source is tried (see Behaviour changes
  (V1e-1b)).
- **Switch.** Local checkouts need no switch (`check-upstream` only asks GitLab
  before one is read). The URL is read only with `api-sources` on (see
  [Remote reads](#remote-reads)).
- **Host.** The URL's host must be allowed for remote reads. A repository's
  entry also needs it to be the primary host or in the repository's
  `gitlab-hosts`. An entry of your global config, or of a group file you trust
  (the file of a folder listed in `trusted-groups`), does not: it works on
  every host that your global `[hosts]` allows for remote reads, and the
  `repo-remote-reads` prompt names that host when a repository turns
  `api-sources` on. A file read there can include further files of the same
  project and ref. Another project on such a host needs its own `sources`
  entry, also with `api-includes`, and `check-upstream` does not ask such a
  host for the checkout of a `sources` path.
- **Pinning.** `ref` is resolved on the include's own host, not on the URL's
  host, so the URL host must serve the same commits (a mirror). The text comes
  from the URL.
- **Credential.** The URL host's own credential: a `[hosts]` binding for that
  host (`token-env` or `registry`), or `CI_JOB_TOKEN` when it is the CI server.
  `GITLAB_TOKEN` goes only to the primary host; any other host is read
  anonymously (see [Credentials](#credentials)).

#### Local checkouts

A `project:` or `component:` include is read from a local checkout when one
qualifies, with no switch, and with no request unless `check-upstream` is on: a `sources` local path, a repository
of this run, or a checkout directly inside a folder listed in the global
`trusted-groups`. Only listed folders give such siblings: not their parents,
not deeper folders (at most 2 048 entries per folder are looked at).

- **What qualifies.** A checkout with a `.git` entry whose `origin` is the
  included project; for a checkout found on its own, the origin host is the
  include's host too. It must be yours or root's (the folder, `.git` and every
  git directory behind a `.git` file), or sit directly in a listed folder. A
  symlinked entry of a listed folder is skipped. In CI,
  `trusted-groups` gives no siblings and accepts no foreign checkout unless
  `group-config-in-ci` is on with a named global config.
- **Literal addresses only.** An include whose project, file, ref or component
  reference holds a `$` (`component: $CI_SERVER_FQDN/…`, GitLab's usual
  component form, or `project: $CI_PROJECT_NAMESPACE/…`) is read neither from
  a checkout nor from GitLab, even with the checkout next door: it `is not read
  (no local copy; api-includes = false)`, or, with `api-includes`, `could not
  be read (its address is not literal (it uses a variable))`. Write the literal
  host and path to have it read. Pinning the include itself is not affected
  (see [Components and includes with a variable](#components-and-includes-with-a-variable)).
- **Refs.** `refs/tags/R`, `refs/remotes/origin/R`, `refs/heads/R`, then a full
  SHA. With no ref, `refs/remotes/origin/HEAD` (your checkout's idea of the
  default branch, as of the last fetch or `git remote set-head`). `ref: HEAD`
  is not read locally.
- **Two clones of a project** in nested listed folders: a run over the outer
  folder reads the clone that is a repository of that run; a run inside the
  project reads the clone in the innermost listed folder. So the rows of the
  two runs can differ.
- **Unusable.** A checkout that uses reftable, is a SHA-256 repository, lacks an
  object (for instance a partial clone) or cannot be opened is passed over. A
  file over 1 MiB, or not UTF-8, is `could not be read (too large)` or
  `(not UTF-8)`, and no other source is asked.
- **Texts.** Reasons start with what was tried: `local copy <dir> has no <ref>`,
  `local copy of sources entry <K> (<layer> config) …`. A `sources` path's
  folder is never printed.
- **Read notes.** `-v` names the copy, ref and commit of an include written in
  a run file only, not of an include written inside a followed file.
- **Limits.** One run decodes at most 1 GiB of git folders to find files and
  takes at most 60 s to find and read them; a copy not searched says `is not
  searched (limit of 1 GiB or 60 s for git folders per run reached)`, and one
  found but not read `could not be read (limit of 60 s for git folders per run
  reached)`. One object decodes in at most 64 MiB. Addresses are limited (host,
  project and ref 255 bytes each; file path, component reference and URL
  1 024). Of a followed file at most 152 includes are looked at (151 decided);
  past that the warning says `at least <n> include(s) not read`.

**Security.** A `sources` URL is a remote read. The host gets only its own
credential, and a repository's entries serve only its own files. On a shared
host, limit the reads with `remote-read-paths` (see [Remote reads](#remote-reads)).

### CI variables

Most pulled references in real pipelines are not written out:
`image: $GO_IMAGE`, `image: registry.example.com/app:$TAG`,
`component: $CI_SERVER_FQDN/g/p/c@1.2.0`. The gitlab-ci plugin reads the
project's pipelines the way GitLab merges them, works out the value such a
reference has, looks that reference up, and writes the pin **where the value is
defined**. It covers `image:`, `services:`, the keys named by
[`image-paths`](#pinning-image-inputs-image-paths), and the references of
components and classic includes. A pipeline is `.gitlab-ci.yml` with the local
files it includes (`include: local:`, plain paths and globs); a CI file that
no pipeline includes (a template for other projects) is read as a pipeline of
its own. A reference without a `$` is pinned in place, as it always was.

Off Unix the variable pass does not run: every file is pinned on its own, as
before, and a note says so (`pin-toolkit: note: CI variables are resolved on
Unix only; this run pins per file`, shown with `-v`).

#### Where the pin goes

| Class (`where`) | The value is… | Example | Written |
|---|---|---|---|
| `literal` | in the reference's own text | `image: $REG/app:1.2` | `image: $REG/app:1.2@sha256:…` (`REG` is untouched) |
| `variable` | a variable that holds the whole reference | `GO_IMAGE: reg.example.com/golang:1.26` read by `image: $GO_IMAGE` | `GO_IMAGE: reg.example.com/golang:1.26@sha256:…` |
| `variable-part` | a variable that holds part of it | `TAG: "1.2.0"` read by `image: reg.example.com/app:$TAG` | `TAG: "1.2.0@sha256:…"` |

The pin goes to the scalar that holds the last character of the reference.
When a reference is built from several variables (`IMG: "$REG/app:$TAG"`,
`image: $IMG`), that is the last variable's value (`TAG`). The class is the
`where` of the [pinning rules](#pinning-policy): `--no-variables` (or
`PIN_TOOLKIT_VARIABLES=false`) adds rules that turn `variable` and
`variable-part` off, so those references are `skipped (pinning off by
--no-variables)` (`… by PIN_TOOLKIT_VARIABLES` for the variable), while `literal` references are still pinned.
`pin.rules` selects them one by one the same way (`where = "variable-part"`,
`style = "off"`).

Several references that read one variable and compose to one artifact are one
group, looked up once and written once. A second run finds the pinned
definition and reports `ok`. `--update` moves the tag at its definition
(`TAG: "1.3.0@sha256:…"`). A tag that spans a variable and literal text
(`image: reg.example.com/app:$V-alpine`) cannot be updated by editing one
place, so the update falls back to a pin: the current tag is pinned at the
reference (`…:$V-alpine@sha256:…`), plain `pinned`, no reason.

#### A row

The row sits at the edit site, the definition for `variable` and
`variable-part`:

```console
.gitlab-ci.yml:2  gitlab-ci:image  pinned  1.2.0 -> 1.2.0@sha256:8793…  # registry.example.com/teama/app:1.2.0  ($TAG used at .gitlab-ci.yml:4)
```

`old` and `new` are the scalar at the row's line (`1.2.0` and the pinned
value), and the reference after `#` is the composed one that was looked up. The
suffix names the variable and up to three reading lines, then `… +n more`.
In JSON the row has `"variable": "TAG"` and `"uses": [{"file": …, "line": 4}, …]`
with every reading line. A row at a reference (class `literal`) has no
`variable`, and `uses` appears only when a reading line differs from the row's
own (a template that several jobs share is one reference, so it has none). A group whose definition is
in a file outside the run (a context file) is reported at its first reading
line in the run. `--check` and `--dry-run` run the whole pass and write
nothing; a group that would be pinned makes `--check` exit `1`.

#### Which variables are written (the reader rule)

A definition is written only if **every read of it is a pull of the same
artifact**. A read is any `$NAME` in the project's pipelines. A pull of a
different artifact is a conflict (`unresolved`, exit `1`, nothing written);
any other read blocks (`skipped`). Where the read sits does not matter.

| Row | Meaning |
|---|---|
| `unresolved ($TAG is used for different artifacts: <ref> (f:l), <ref> (f:l), … +n)` | one variable, two artifacts (`app:$TAG`, `worker:$TAG`) |
| `unresolved (resolves to different artifacts per job: <ref> (job a), <ref> (job b))` | a template whose variable differs between the jobs that use it |
| `skipped ($APP_VERSION is also used at f:l (script))` | another reader: a `script:` (a pushed tag included), a use that is `off` (`(pinning off by <rule>)`) or `(ignored)`, or another variable that reads it and is itself read by a non-image (`($PUSH_ARGS)`) or by nothing in the files, so only through the environment (`($TC_IMAGE, read only through the environment)`) |
| `skipped ($NAME is also used at f:l, which cannot be resolved (<reason>))` | a reader that could not be resolved, so the tool does not know what it pulls |
| `skipped ($NAME is also used at f:l (read through an alias))` or `(read through !reference)` | a YAML alias or `!reference` reads the same scalar |
| `skipped ($NAME is defined in f, which is not in this run's files)` | the definition is in a file the run does not write (class `outside`) |
| `skipped ($NAME is pinned in different styles by its uses: …)` | rules give the readers different styles |

An alias or `!reference` that reads an image position counts as a reader even
when its value has no `$`. With `.x: {img: &i reg.example.com/app:1.0}`,
`IMG: *i`, `a: {image: *i}` and `b: {image: other.example.com/mirror/$IMG}`,
the literal at the anchor is also `a`'s image, so it is not written for `b`:
`skipped ($IMG is also used at f:l (read through an alias))`. This holds at the
places `image-paths` names under `variables:` too (`TOOLS_IMAGE: *i`). A use
whose own scalar is read through an alias elsewhere is `skipped (the reference
is also read through an alias at f:l)` (`…through !reference at f:l`).
The same holds for include entries, with or without variables: an anchored
`ref` that any alias reads is not pinned. That covers another include entry
(`ref: *tpl`, `<<: *entry`, `- *entry`; also an entry of a job's
`trigger: include:`), because one commit SHA cannot be right for two projects,
and an alias anywhere else (`variables: {R: *tpl}`, which a child's
`trigger: include:` may read as `ref: $R`).

Listing a variable's scalar in `image-paths` declares it an image, and then
readers of it that only read the same value do not block it (`docker pull
$IMG` beside `image: $IMG`). The waiver applies only to readers that see the
group's value: a reader of another value, or one that reads through another
variable, still blocks.

**What the tool cannot see: `variable-part` is the risky class.** A variable
that CI/CD settings, a group, the instance, a trigger or a dotenv report
defines outranks the value in the YAML, so the pinned definition may be dead
while the row says `pinned`. A reader that uses only the environment (a
`make` target, `./build.sh`, `docker build --build-arg TAG`, testcontainers)
is invisible: with `variable-part` on, the digest in `TAG: "1.2.0@sha256:…"`
reaches it and breaks a pushed tag or a version string. A variable read by
nothing in the files that reads another variable (`PUSH_ARGS`) counts as such
a reader. A `variable` definition is lower risk: a reader gets a valid
reference to the same artifact. Switch `variable-part` off
(`where = "variable-part"`, `style = "off"`) where scripts read partial values
from the environment. The tool also cannot see other projects that include a
template of this one (the orphan note below).

#### Why a reference is skipped

Every reference that cannot be resolved gets its own `skipped (<reason>)` row
at its own line, one per distinct line and reason, in run files only. The
common reasons:

| Reason | Meaning |
|---|---|
| `$NAME is not defined in the CI files (a settings, group, instance or run-time variable)` | no file defines it; `$NAME is not defined in <f> or its includes (no file in this repository includes <f>)` for a template |
| `$CI_COMMIT_TAG is set at run time` | a `CI_*` or `GITLAB_*` value that only the job knows |
| `$CI_REGISTRY_IMAGE cannot be computed here (own registry path unknown (…))`, `$CI_SERVER_FQDN cannot be computed here (GitLab host not configured)` | a predefined value the tool cannot derive offline: see [the own registry path](#trust) and the computed hosts below |
| `$NAME in include: (CI-file variables do not apply here; GitLab reads it as empty)` | GitLab does not expand a `variables:` entry of the CI file in `include:`, so `@$VER` is skipped |
| `$[[ inputs.version ]] interpolation (step 2)`, `$$ escape (not modelled)`, `unsupported expansion …` | syntax the tool does not evaluate |
| `unquoted 1.20 is read by GitLab as … (quote it)` | an unquoted YAML scalar GitLab reads as another type |
| `$NAME comes from parallel:matrix`, `$NAME is set by rules:variables (f:l)`, `$NAME has expand: false and contains $` | a value that differs per run |
| `$NAME is overridden by a conditionally included file (<f>)`, `$NAME is not overridden when <f> does not match`, `$NAME has options: (the value must stay one of them)` | a definition the tool must not edit, or one a conditional include may change (`frozen`, `policy`) |
| `the reference ends in $NAME (computed; nothing to edit)`, `edit site has escapes`, `no safe place for comment` | the pin has no place to go |
| `unresolved (stale pin sha256:<12 hex> kept: <reason>)` | a held pin whose recorded tag moved on cannot be rewritten, for `<reason>`: `no safe place for comment; write one tag per image in the comment`, `in a context file`, `edit site has escapes`, `no safe place for comment`; exit `1`, also without `[pin.resolve-anyway]` |
| `no editable position: the value comes from an anchor or !reference` | the scalar is not written at the use |
| `include <label> is not followed in this version`, `include <label> cannot be followed (<why>)` | the pipeline is incomplete, see Includes below (class `follow`) |
| `include <label> is not read (local copy <dir> has no <ref>; api-includes = false)`; in place of `has no <ref>` also `has no file <file> at <ref>`, `uses reftable`, `is a SHA-256 repository`, `lacks an object`, `lacks an object (partial clone)`, `cannot be opened`, `is owned by another user` or `is not searched (limit of 1 GiB or 60 s for git folders per run reached)`; `local copy of sources entry <K> (<layer> config) …` for a `sources` path | a checkout was tried and passed over; the text names the first one (class `follow`), see [Local checkouts](#local-checkouts) |
| `include <label> is not read (no local copy; api-includes = false)`, `include <label> is not followed (follow = false)`, `include <label> could not be read (<why>)`, `$TAG is defined in <label>, an external include (read only)` | a followed include is not read (class `follow`), or a followed definition is not pinned (class `outside`); see Behaviour changes (V1e-1a) |
| `the project model exceeds its limit (raise limits.project-units)` | see Limits |
| `unresolved (internal: …)` | the tool's own check refused the edit: `edit changes another reference`, `uses route differently`, `overlapping edits`, `edit outside the run files` (a splice would land in a file the run does not write), `reference not modelled`; exit `1`, nothing is written for it |

A reference that the pass cannot model at all is never guessed: a per-file pin
at a `$` reference would be a guess, so it is `unresolved (internal: reference
not modelled)`. A per-file pin that would land at a definition any reference
reads from outside a passing group (a variable in `image-paths` whose group
was refused or failed) is dropped, and the row says why in the wording above.

#### The check after planning

Before anything is written the tool applies every planned edit in memory,
reads the project again and compares. Every reference of an edited group must
read as the planned text, and every other reference must read as before. A
reference that resolved before and no longer does (or conversely), or that
resolves to something else, fails the check. A reference that could not be
resolved before and still cannot is unchanged, whatever its reason says, so it
never blocks an edit. A failing file loses its edits: its rows are
`unresolved (internal: edit changes another reference)`, and the check runs once
more over what remains. If it fails again, no edit is written to the files
that references read.

#### Includes, and `strict-resolution`

Run files and their local includes are read from the local copy. A
`remote:` or a `template:` item makes its pipeline incomplete in this version:
the file may define or redefine variables, so every variable reference in that
pipeline is `skipped (include <label> is not followed in this version)` (class
`follow`). A `project:` or `component:` include is read from a `sources` entry
or a local checkout (see [Local checkouts](#local-checkouts)) or, with
`api-includes`, from the API (see [Remote reads](#remote-reads)). When none
serves it, the references of its pipeline are skipped; without `api-includes`
as `skipped (include <label> is not read (no local copy; api-includes =
false))`, where a `local copy …` text replaces `no local copy` when a checkout
was tried. The include item itself is still pinned. An include
that cannot be read (`not found`, `empty file`, `not a mapping`, `include
cycle`, more than 150 includes, `outside the repository`) skips the pipeline's
variable references the same way, with `include <label> cannot be followed
(<why>)`.

A glob that matches no file is such a case by default (`no file matches`):
GitLab includes nothing, but the tool cannot tell a typo from that.
`strict-resolution = false` (`--no-strict-resolution`,
`PIN_TOOLKIT_STRICT_RESOLUTION=false`, or `plugins.gitlab-ci.strict-resolution`)
reads it as GitLab does; that is the weaker setting and it is named on stderr
([Guards](#guards-and-what-weakens-them)).

A glob lists the project's files with the walk's ignore rules
([Which files are pinned](#which-files-are-pinned)), so a file that is tracked
but ignored (`git add -f`) is not seen by it, and an ignore file that is not
read gives the same `ignore file not read (<reason>)` warning once.

#### Components and includes with a variable

A component whose host is `$CI_SERVER_FQDN` or `$CI_SERVER_HOST` (also
`${CI_SERVER_FQDN}`), as an include item, a single mapping or a root key, is
pinned at the use site with the variable text kept
(`component: $CI_SERVER_FQDN/g/p/c@<sha>  # 1.2.0`). The computed host goes
through the same gates and credential lookup as a literal host. The host is
known when the primary GitLab host is not gitlab.com, or when the origin's
host is in `plugins.gitlab-ci.gitlab-hosts`. On gitlab.com (a gitlab.com CI job
as well) it is not known, so `$CI_SERVER_FQDN/…` stays unpinned
(`$CI_SERVER_FQDN cannot be computed here (GitLab host not configured)`) unless
`gitlab-hosts` lists gitlab.com: the choice errs to not guessing. An include
`project: $CI_PROJECT_NAMESPACE/shared` with `ref:` is pinned at the `ref`.
A commit-pinned include in flow style whose version comment follows the
closing `}` is left as it is: that comment is not read as the recorded tag,
so the include is `ok` and nothing is requested.

#### Orphans

A variable pinned in a file that no pipeline of the project includes ends the
run with the summary note described under
[Verbosity and the summary](#verbosity-and-the-summary): other projects that
include the template are not checked.

#### Limits

`limits.project-units` (default 19 500 000, bounds 100 000 to 100 000 000) caps
the work of one project model: nodes, copies and recorded reads each cost
units, about 20 B of heap per unit for usual files (long variable values need up
to twice that, and a hostile followed file
reaches about 40 B per unit, 1.3 GB for a run at the default). Templates with
many images need more units than before V1e-1d and V1e-2a. The default fits a 2 MB
extends-heavy configuration (about 70 % of it), as one file or as many
includes. A file reserves 9 units per byte before it is parsed, so one file
above about 2.17 MB (the setting ÷ 9 bytes; it scales with the setting) is
refused; GitLab itself allows 2 MiB. The scan for other readers has a step cap
that is proportional to the setting; a project that needs more is skipped too.

Past a limit the model stops and every variable reference of the project is
skipped, with the cause named: `skipped (the project model exceeds its limit
(raise limits.project-units))` for the budget and `… exceeds its scan limit …`
for the scan. No variable is written. A reference with no `$` is not affected
and is pinned as usual, exactly as with `--no-variables`: an anchored literal
image that a variable reads through an alias (`IMG: *im`, then
`image: mirror.example.com/$IMG`) is pinned at the anchor, and the mirror
reference then carries the anchor's digest. If the second model of the check exceeds, every edited
group is `unresolved (internal: the project model exceeds …)` and no variable
edit is written.

Past the limit every `$` reference in a run file still gets its own `skipped`
row (as before the variable pass), so a file of a million references makes a
million rows: a 4 MiB `services: [$A, …]` list gave 1.4 million rows and about
2.4 GB of peak memory. Keep such a generated file out of `files`.

`--concurrency` bounds the lookups of one plugin pass (the group lookups and the
per-file lookups of a plugin together), not each file.

### Helm charts in scripts (helm-oci)

> [!WARNING]
> **Needs Helm ≥ 3.18.** Helm ≤ 3.17 silently pulls
> `oci://h/c:V@sha256:D` by tag (the digest is ignored) and pins only the
> `oci://h/c@sha256:D --version V` form, whose `--version` it does not
> check; Helm 3.17 is out of upstream support — upgrade to ≥ 3.18. On
> older Helm, switch the kind off: a `[[pin.rules]]` entry with
> `what = "gitlab-ci:helm-oci"` and `style = "off"` (or
> `--pin gitlab-ci:helm-oci=off`).

The `helm-oci` kind (default on) pins OCI charts that `helm install`,
`upgrade`, `template`, `pull`/`fetch` and `show`/`inspect <what>` read in
script lines (`script`, `before_script`, `after_script`; plain, quoted,
literal `|` and folded `>` items). Only the chart word is rewritten — the
digest of the chart manifest is appended, the version stays where it was:

```yaml
script:
  - helm install r oci://ghcr.io/org/charts/app --version 1.0.0
  - helm template d oci://ghcr.io/org/charts/app:1.1.0
  - helm show values oci://ghcr.io/org/charts/app
# →
script:
  - helm install r oci://ghcr.io/org/charts/app@sha256:<digest> --version 1.0.0
  - helm template d oci://ghcr.io/org/charts/app:1.1.0@sha256:<digest>
  - helm show values oci://ghcr.io/org/charts/app:2.0.0@sha256:<digest>
```

The version is the `--version` value or the `:tag` of the chart word (a
`+` in a version is looked up as `_` in the tag, as Helm does); without
either, the highest stable semver tag is pinned and written as
`:{version}`.

A **range** (`--version ~1.2`, `'>=1 <2'`, `1.x`) becomes the version that Helm
would take now, and the digest of that version:
`oci://h/c --version ~1.2` → `oci://h/c@sha256:<digest> --version 1.2.7`,
reported as `pinned (--version ~1.2 -> 1.2.7)`. The range is not kept: a
script line has no safe place for a comment.

Not a target (no row): `helm push`, a chart in a variable
(`helm install r $CHART`), wrapped helm (`sudo`, `env`, `timeout`,
`xargs`, `bash -c`, `docker run … helm`), `echo "helm …"`, the value of
`-f`/`--values`, and anything after a heredoc (`<<EOF`) in the same item.

Skipped without a registry request (the row says why), for example:

- `templated reference` — `$…` in the chart word or `--version`
- `version range ~1.2` — a range `--version` next to a tag or digest in the
  chart word, or one that cannot be edited
- `chart tag 1.1.0 and --version 1.0.0 differ`
- `--version given twice`
- `several charts share one --version`
- `--devel without --version`
- `unknown helm flag --frobnicate before the chart`
- `escaped script item` — a single-quoted YAML item with `''` or a
  double-quoted one with `\`
- `unsupported shell quoting`
- `unparseable reference`

A reference that answers but is not a chart is
`unresolved (not a helm chart: …)`.

`--update` bumps exact chart versions, pinned or not, within the same
major (`--update-major` crosses it): the `--version` token and the digest
are rewritten (`--version 1.0.0` → `--version 1.2.0`, reported as
`updated (--version 1.0.0 -> 1.2.0)`); a `:tag` is bumped in the chart
word. A version that was a range follows the major version from then on.
Chart tags carry no dates, so with
`--min-age-days` and `pin.release-age-unknown = block` an update is
`skipped (release age unknown (ghcr.io; pin.release-age-unknown = block))`.

Moved tags fail closed: on Helm ≥ 3.18 a pinned chart whose tag moved
breaks `helm` until it is re-pinned. The [moved-tag guard](#moved-tags)
treats a chart like an exact image tag and warns by default:
`tag moved: 1.0.0 was sha256:000000000000, now sha256:…; re-pinned (moved-tags.image-exact = warn)`.
Chart versions are meant to be immutable, so a stricter rule is one line:

```toml
[moved-tags]
rules = [{ match = '^oci://', action = "block" }]
```

To change a chart version by hand, also delete `@sha256:…` — or let
`pin-toolkit --update` bump it; a `--version` edit that keeps the old
digest is reported as `tag moved: …` and is blocked under
`image-exact = block`.

The `ignore` key of a chart is `oci://host/repo:version` (`+` kept, e.g.
`oci://ghcr.io/org/charts/app:1.1.1+build.5`); `oci://ghcr.io/org/charts/app*`
matches every version of `app`.

Charts built by the pipeline: a pull directly under a literal
`helm push … oci://host/path` destination of the **same file** (any job)
is `skipped (pushed in this pipeline)` without a registry request — every
`oci://host/path/<name>`, also one the pipeline did not push there. Not
detected: pushes in another file of the pipeline (`include: local:` —
detection is per file), templated (`$…`) or wrapped push destinations
(`sudo helm push`, `bash -c "helm push …"`), `helm cm-push`,
`oras push`, and charts built in other pipelines — use
`ignore = ["oci://host/path/name*"]` for those.

Limitations: Helm's own `registry.json` / `$HELM_REGISTRY_CONFIG` logins
are not read — use the registry logins of [Per-host
logins](#per-host-logins) (docker `config.json`, `GITHUB_TOKEN`, …); wrapped
helm (`sudo`, `env`, `timeout`, `xargs`, `bash -c`) is not recognized.

### Pinning image inputs (image-paths)

pin-toolkit does not look for image-valued inputs by their names: a name like
`image_name: myapp` is not an image. Name the keys to pin in
`[plugins.gitlab-ci] image-paths` (repository or group file) or with `--image-path`.

A component author pins the default of its image input in the component project:

```toml
# .pin-toolkit.toml in the component project
[plugins.gitlab-ci]
files = [".gitlab-ci.yml", "templates/*.yml"]
image-paths = ["spec.inputs.image.default"]
```

A consumer pins the image it passes to an include:

```toml
# .pin-toolkit.toml in the consumer project
[plugins.gitlab-ci]
image-paths = ["include.*.inputs.image", "include.inputs.image"]
```

`include.*.inputs.image` matches the list form (`include: [{component: …,
inputs: …}]`); `include.inputs.image` matches a single `include:` mapping.
List the one your files use, or both.

For one run: `pin-toolkit --image-path spec.inputs.image.default`.

- **Pinning a default changes it for every consumer.** Pin the one input you
  mean, `spec.inputs.image.default`. Do not write `spec.inputs.*.default`: it
  pins the default of every input, and the inputs that are not images too.
- **Syntax.** A path is dot-separated segments. A segment is a key, or `*`,
  which matches exactly one key or sequence index. The whole path must match,
  and a key cannot contain `.`, `*` or whitespace. Hidden jobs (names that
  start with `.`, like `.tpl`) are matched with `*`, as in `*.inputs.image`;
  list indices such as `[0]` are not supported: write `include.*.x`, not
  `include[0].x` (that never matches).
- **Where.** Every YAML document of a matched file is searched.
- **What.** Only a scalar that matches is pinned, as kind `image`: the same
  pinning, comments, `--update` and `ignore` rules as `image:`, and
  `--pin gitlab-ci:image=off` turns it off.
- **Built-in locations keep their kind.** A value that a built-in rule already
  claims (`image:`, `services:`, `component:`, the keys of an `include:` mapping)
  is never pinned twice and never changes kind: `*.services.*` stays `service`,
  and `include.*.ref` matches no image. An include item's `component` is
  pinned as `component` (G1), not as an image input.
- **Errors.** An invalid path exits `2`, for example
  `pin-toolkit: --image-path: invalid path "im*ge": "*" must be a whole segment`.

### Multi-registry support

Image pinning works on **every docker-v2 registry host** — `docker.io`,
`ghcr.io`, GCP Artifact Registry, ECR (public and private), JFrog
Artifactory, and any self-hosted registry.

#### Per-host logins

| Registry host | How to authenticate |
|---|---|
| `docker.io` | `DOCKERHUB_USER` + `DOCKERHUB_TOKEN` (env, used first) or `~/.docker/config.json` |
| `ghcr.io` | `GITHUB_TOKEN` (a PAT with `read:packages`), sent as Bearer on the token request, or config.json |
| GCP Artifact Registry (`<region>-docker.pkg.dev`) | `gcloud auth configure-docker <host>` configures `credHelpers` → `docker-credential-gcloud`, which answers Basic `oauth2accesstoken` + an access token; `docker-credential-gcloud` must be in an absolute `PATH` directory (see credential helpers below) |
| Azure Container Registry (`<name>.azurecr.io`) | `az acr login --name <name>` — writes an `identitytoken`, used as an OAuth2 refresh token (`POST grant_type=refresh_token` to the token realm); it beats the placeholder `auth` in the same entry |
| ECR public (`public.ecr.aws`) | none — anonymous |
| ECR private (`registry-…amazonaws.com`) | `docker login -u AWS -p "$(aws ecr get-login-password …)" registry-…` — lands in config.json. SigV4 credential minting is deliberately **not** in the tool |
| JFrog Artifactory / self-hosted | `docker login <host>` — lands in config.json; both `Basic` and `Bearer` challenges are handled |

Credentials are looked up per **(host, repository)**: the host with its
port (`index.docker.io` and `registry-1.docker.io` count as `docker.io`)
and the repository as the registry API names it (`library/alpine` for a
Docker Hub official image). The sources are tried in tier order; the
first source that yields credentials wins:

| Tier | Sources, in order | Used when |
|---|---|---|
| T1 env | `GITHUB_TOKEN` → `ghcr.io` (Bearer); `DOCKERHUB_USER` + `DOCKERHUB_TOKEN` → `docker.io` (Basic) | non-empty |
| T2 named files | 1. `$REGISTRY_AUTH_FILE` 2. `$DOCKER_CONFIG/config.json` | the variable is an absolute path |
| T3 default files | 1. `$XDG_RUNTIME_DIR/containers/auth.json` 2. `$XDG_CONFIG_HOME/containers/auth.json`, or `$HOME/.config/containers/auth.json` when `XDG_CONFIG_HOME` is unset, empty or relative 3. `$HOME/.docker/config.json`, only when `DOCKER_CONFIG` is unset | `XDG_RUNTIME_DIR` / `XDG_CONFIG_HOME` absolute; `HOME` absolute |

- A relative or empty location is ignored, `HOME` included (a relative
  path would point into the scanned repository). A set `DOCKER_CONFIG`
  hides `~/.docker/config.json`, even a relative one (which is itself
  ignored), as with Docker.
- `$REGISTRY_AUTH_FILE` does **not** hide the other files: it is the
  first T2 file and the others still follow. (This deviates from the
  containers tools, which read only that file when it is set.)
- The podman/skopeo files (`containers/auth.json`) come before
  `~/.docker/config.json`: with a podman login and a docker login for
  the same host, the podman entry is used.
- **First file wins, no cross-file merge:** the first file that yields
  credentials for the (host, repository) is used, even when a later file
  has a more specific entry.
- A missing, unreadable or malformed file is never fatal; it is skipped.

Within one file the steps are, in order (the first that yields wins):

1. `credHelpers[host]`: a host-specific credential helper;
2. repository-path `auths` keys, the longest path-segment prefix first:
   for `host/a/b/c` the keys `host/a/b/c`, `host/a/b`, `host/a`
   (`host/a` never covers `host/ab`); an unusable entry is skipped;
3. `credsStore`: the global credential helper;
4. host `auths` keys: for Docker Hub `https://index.docker.io/v1/`,
   `https://docker.io`, `index.docker.io/v1/`, `docker.io`; for any other
   host `{host}`, `https://{host}`; then other spellings of the same host
   (`http://{host}`, `https://{host}/path`) in key order. The first
   present entry decides; an unusable one yields nothing.

Keys are compared without an `http://`/`https://` prefix or a trailing
`/`, the host part ASCII-case-insensitively (D99) and a repository path
after it case-sensitively; within one file the lowercase-host spelling
of a key beats a case variant of it (`ghcr.io` over `GHCR.io`). A key with a scheme is host-wide, as in
Docker and podman: `https://ghcr.io/org-a` covers all of `ghcr.io`; for
a per-repository login write the key without a scheme (`ghcr.io/org-a`).
A Docker Hub repository key names the API repository, so official
images need `library/`: `docker.io/library/alpine`, not
`docker.io/alpine`. A non-empty `identitytoken` in an entry is an
OAuth2 refresh token and wins over the entry's other fields (it is
exchanged by a form `POST` to the token realm, never a `GET`);
otherwise `username` + `password` are Basic credentials, otherwise the
`auth` field (base64 `user:password`, what `docker login` writes) is. A
registry token is only ever sent to the host it was issued for,
and reused only with the credentials that obtained it. Run with
`--debug` to see which source won for each (host, repository) and which
files were searched (`creds <host>/<repo>: …`).

Credential helpers (steps 1 and 3) run as `docker-credential-<name> get`,
with the server on stdin (`https://index.docker.io/v1/` for Docker Hub,
else `host[:port]`), as Docker does. They are isolated:

- A helper runs only after a registry challenge from that host, never
  for a host that did not ask, and at most once per (helper, server) in
  a run.
- `<name>` must match `[A-Za-z0-9_.-]+`. The program is looked up in the
  absolute `PATH` directories only (an empty or relative entry, which
  would point into the scanned repository, is never searched) and run by
  its absolute path, without a shell.
- It gets a reduced environment, nothing else: `HOME`, `USER`,
  `LOGNAME`, `TZ`, `TMPDIR`, `DOCKER_CONFIG`, the locale (`LANG`,
  `LANGUAGE`, `LC_*`), display, D-Bus, GnuPG and SSH-agent variables,
  the proxy variables, the CA-bundle variables (`SSL_CERT_FILE`,
  `SSL_CERT_DIR`, `NIX_SSL_CERT_FILE`, `REQUESTS_CA_BUNDLE`,
  `CURL_CA_BUNDLE`), and every `XDG_*`, `AWS_*`, `CLOUDSDK_*`,
  `GOOGLE_*`, `AZURE_*` and `PASSWORD_STORE_*` variable; `PATH` holds
  its absolute entries only.
  pin-toolkit's own credential variables (`GITLAB_TOKEN`,
  `CI_JOB_TOKEN`, `DOCKERHUB_USER`, `DOCKERHUB_TOKEN`, `GITHUB_TOKEN`)
  are never passed, nor is any variable whose value is one of
  pin-toolkit's tokens (a `[hosts]` `token-env` variable, for example),
  even when its name is on the list.
  Its working directory is `HOME` when that is an absolute path to an
  existing directory, else `/`; never the repository.
- Its output is never logged: stderr is discarded, stdout (at most
  64 KiB) is only parsed. A failure is one `--debug` line with a fixed
  reason (`helper docker-credential-<name> for <server>: …`).
- It is stopped after 30 s. Programs it started itself are not killed
  (they end on their own); the run does not wait for them.
- A failing helper, or a store that has no entry, yields nothing and the
  next step is tried: a `credsStore` miss falls through to the host
  `auths` keys, and likewise a `credHelpers[host]` miss falls through to
  the repository-path `auths` keys, `credsStore` and the host keys.
  (This deviates from Docker, which ignores `auths` when `credsStore` is
  set; Docker and podman also stop at a `credHelpers` entry.) A helper
  answer with the user `<token>` is an OAuth2 refresh token, like
  `identitytoken`.

#### Fail loud (no silent skips)

When a registry demands auth — anonymous 401 with the token request
denied, or a `Basic` challenge — and no credentials are configured for
that host, the reference is `unresolved` with a login hint and the exit
code is `1`:

- `ghcr.io`: `unresolved (ghcr.io: token denied — set GITHUB_TOKEN (PAT with read:packages) or docker login ghcr.io)`
- other hosts: `unresolved (<host>: token denied — docker login <host>)`; a `Basic` challenge with no (or Bearer-only) credentials reports `unresolved (<host>: registry requires basic login — docker login <host>)`

Everything else in the file is still resolved and written (partial-write
semantics).

## Plugin: helm

The helm plugin pins container images in Helm values files (`values-image`)
and version ranges of chart dependencies (`chart-dependency`). It is on by
default. `helmfile-release` (helmfile) is planned. `pin-toolkit helm` and the
`pin-helm` alias run it alone.

Default `files` (relative to the project root, as for every plugin):
`**/Chart.yaml`, `**/requirements.yaml`, `**/values.yaml`,
`**/values.yml`, `**/values[-.]*.yaml` and `**/values[-.]*.yml`, so `values-prod.yaml`, `values.prod.yml` and a
vendored `charts/app/values.yaml` are read. Helmfile files are not read yet.
Images resolve through the same OCI path as gitlab-ci
images: the per-host credentials, the [release age](#release-age-guard) and
[moved-tag](#moved-tags) guards and `--update` all apply.

### Values images (values-image)

Every key that ends in `image` (ASCII, case-insensitive) is an image key,
at any depth, in any document, in sequences and in flow style: `image`,
`sidecarImage`, `baseImage`. `images`, `imageName` and `imagePullPolicy`
are not. An image key takes one of two forms:

- **String** (`image: nginx:1.25`, `image: "ghcr.io/o/a:v1"`): as an
  image in gitlab-ci. A tag is required. It is pinned as
  `nginx:1.25@sha256:<d>`; quotes and a trailing comment are kept. An
  empty or null value, and an unquoted bool or number
  (`alwaysPullImage: false`, `useImage: 3`), is no image: no row.
- **Map**: a mapping under an image key with a non-empty `repository`:

  ```yaml
  image:
    registry: docker.io          # optional
    repository: bitnami/nginx
    tag: "1.25.3-debian-12-r0"   # or version: when there is no tag key
    digest: ""                   # optional digest key, see below
  ```

  The reference is `registry/repository:tag`, or `repository:tag` when
  `registry` is empty or absent. `tag` is used when the key exists, else
  `version`. Flow style (`{repository: nginx, tag: "1.25"}`) works too.

**The digest of a map.** Its digest key decides where the digest goes:

| The map has | `pin` writes | Notes |
|---|---|---|
| `digest:` (empty, null, or a `sha256:` digest) | `digest: "sha256:<d>"`; the tag is kept | an existing digest is checked and re-pinned when the tag's digest has moved. Single and double quotes are kept; a plain or null value becomes bare `sha256:<d>` |
| `sha:` (bare hex) | `sha: "<64 hex>"`; the tag is kept | for charts that render `@sha256:{{ .sha }}`, such as kube-prometheus-stack. Empty is filled; 64 lowercase hex is checked and re-pinned like `digest:`; any other value is `skipped (sha is not 64 lowercase hex)` |
| neither | `tag: "1.2.3@sha256:<d>"` (the default) | with `plugins.helm.values.tag-digest = false`: `skipped (no digest key)` |

`--update` writes the new tag with the new digest: `tag: "1.27.0"` with
`digest: "sha256:<d'>"` (digest form), `tag: "1.27.0@sha256:<d'>"` (tag
form), or `tag: "1.27.0"` with `sha: "<hex>"` (sha form). A written tag is
always quoted, and the tag never gains `@` in the digest or sha forms.

- **`tag-digest` (O2).** The default writes the digest into the tag of a
  map that has no digest key. Set it in the repository file only:
  `[plugins.helm]` with `values = { tag-digest = false }` (key
  `plugins.helm.values.tag-digest`, see the [Settings reference](#settings-reference)).
  `false` skips such maps; it never stops the check of a digest already in
  the tag (`tag: "1.25@sha256:…"` is always checked).
- **Numeric tags.** Helm renders an unquoted `tag: 1.20` as the number
  `1.2`, so the chart deploys `nginx:1.2` today. The write is quoted and
  pins `1.20`: the deployed tag changes. Check numeric tags before the first
  run.
- **`global.imageRegistry`.** Each map resolves against its own
  `registry`; the digest is taken from the registry written in the image
  value. A pure pull-through mirror serves the same digest; a mirror that
  rebuilds images does not. When the file sets a non-empty top-level
  `global.imageRegistry`, a map without its own non-empty `registry` is
  `skipped (global.imageRegistry set)`: charts built on bitnami-common pull
  it from the global registry, and a virtual repository there may serve
  another image for the Docker Hub name (dependency confusion). Write the
  registry into the map (`registry: docker.io`) to pin it. Image strings
  are not affected.
- **Templated values** (`{{ … }}`) are masked and skipped, including an
  unquoted `image: {{ .Values.image }}` and `tag: "{{ .Chart.AppVersion }}"`.
  A `{{` inside a YAML comment masks nothing. A template that spans YAML
  structure is a file error, `template spans YAML structure` (exit `2`,
  nothing written), so it cannot hide an image: a `{{` whose `}}` sits in
  another scalar (`a: "{{"` … `b: "}}"`), an unbalanced `{{` in a block
  scalar, a `{{` in a comment the scan does not recognise as one, or a
  `}}` inside a Go string (`- {{ "}}" }}`) that leaves a stray quote. In a
  single-quoted value, `'{{ "}}" }}'` stays `skipped (templated)`. Not
  checked: a template within one line of a flow collection that swallows
  the next entries (`{a: x {{, image: y, b: }} }`).
  A template that starts a line indented deeper than the value's key, right
  after the value (`tag: 1.25` with `    {{ .Values.suffix }}` below it), or
  between the key and the value, continues that value: `skipped
  (templated)`; so does one below an empty `digest:`. A template line at the
  key's indent or less (`{{- if … }}` between sibling keys) is structure.
  Template-only lines inside a block scalar (`config: |` followed by
  `{{- if … }}`) do not stop the scan: such a file is read as Helm reads
  it, as plain YAML, when every template in it is inside one value; the
  block scalar is never written, and the images around it are found.
- **Anchors and merge keys.** A field that would be written and whose anchor
  an alias uses elsewhere (`tag: &v "1.4.2"` with `tag: *v` in another map)
  is `anchored value`: a rewrite would change every alias user too. An image
  map whose own mapping anchor is aliased is `anchored value` as well. A map
  with a `<<` merge key is `merge key`, since its fields may come from
  another mapping; this includes a map whose `repository` can only come from
  there (`image: {<<: *base, tag: "2"}`, row at its first own field). A map
  whose image fields all come from `<<` (`image: {<<: *base}`) has no field
  of its own to report at and gets no row. An image value that is an alias
  (`image: *img`) has no row: its definition is scanned where it is.
- **Duplicate keys.** Helm keeps the last of two equal keys without a
  warning. An image key with two values in one mapping, or an image map
  with a field (`registry`, `repository`, `tag`, `version`, `digest`, `sha`,
  `imageDigest`) twice, is `duplicate key`: pinning the first value would
  report a pin that Helm does not deploy. Remove the duplicate.

**Skipped rows** send no request. The reason is shown as `skipped (…)`,
and the reference is the value as written (a map: the parts it has), so
`ignore` patterns match it:

| Reason | When |
|---|---|
| `templated` | a value or field used for the reference holds a template |
| `block scalar` | the value is a literal or folded block (`\|`, `>`) |
| `multi-line scalar` | the value continues on the next line |
| `alias or tag` | a used field is an alias (`*v`) or carries a tag (`!custom`) |
| `anchored value` | see above |
| `merge key` | see above |
| `duplicate key` | an image key twice in one mapping, or an image map field twice (see above) |
| `no tag; the chart may supply it` | no tag (or an empty one): the chart may take `.Chart.AppVersion`, so the row is not pinned to `latest` |
| `unparseable reference` | the composed reference does not parse |
| `escaped characters` | an image string in double quotes with a `\` escape (`"nginx\x3a1.25"`): the edit works on the bytes as written, so it is not rewritten. Map fields are written whole and are not affected |
| `image map without repository key` | the ingress-nginx shape: `controller.image: {image: ingress-nginx/controller, tag, digest}`; the repository is under `image`, not `repository` |
| `unsupported digest key: imageDigest` | an `imageDigest` key, with any value |
| `several digest keys` | both `digest` and `sha` |
| `sha is not 64 lowercase hex` | a non-empty `sha` that is not 64 lowercase hex (`sha256:<hex>`, upper case) |
| `digest in tag and digest key` | a digest key next to a `@sha256` in the tag |
| `empty digest key in flow mapping` | a flow map with an empty `digest:` (`{repository: nginx, tag: "1.25", digest: }`) |
| `no digest key` | `tag-digest = false` and no digest key or tag digest |
| `global.imageRegistry set` | a map without its own non-empty `registry` in a file that sets a non-empty top-level `global.imageRegistry` (see above) |

**Limits of the scan.** Images are found in values files only. A chart template that
reuses a value under another key (`{{ .Values.app.image.tag }}` in a worker
template) renders an image the scan does not see. Whether a chart uses the
digest that is written is a property of its templates, so check once per
chart with `helm template`; every image must show `@sha256:`:

```console
$ helm template <chart> -f values.yaml | grep 'image:'
```

**The O2 risk.** The tag form changes the `tag` a chart reads. A chart that
uses `.tag` in labels, in `semverCompare`, or to fill a semver-parsed custom
resource `version` (prometheus-operator does this for Prometheus and
Alertmanager) receives `v0.28.1@sha256:…`. This applies only to charts
without a digest key: a chart with a digest key keeps its tag. The named
example, kube-prometheus-stack, has a `sha:` key on each image and takes the
sha form. Any other such chart needs `values = { tag-digest = false }` in
the repository file, or `ignore` for its images. The sha form has the same
kind of risk: a chart that expects `sha256:` inside `sha` renders
`repo@<hex>`, so `ignore` its images (`helm template` shows it).

**Conflicts with gitlab-ci.** `.gitlab/ci/values.yml` and
`values.gitlab-ci.yml` are claimed by both plugins. Walked, such a file is a
per-file error, `… is claimed by gitlab-ci and helm (narrow their files
globs, or choose one: pin-toolkit <plugin> …)`; the other files still run.
Named on the command line it exits `2` before the run. Resolve it by
narrowing one plugin's `files` (a list replaces that plugin's defaults), or
by naming one plugin with a subcommand: `pin-toolkit helm .gitlab/ci/values.yml`.

**Opt-outs.** `[plugins.helm] run = false` (all-plugins runs only),
`--skip helm`, a `[[pin.rules]]` entry with `what = "helm:values-image"` and
`style = "off"`, or `--pin helm:values-image=off`. For vendored subcharts, narrow `files` or add
an `ignore` pattern.

### Chart dependencies (chart-dependency)

A version range in `dependencies` of a `Chart.yaml` or `requirements.yaml`
lets every `helm dependency update` take another chart. It becomes the exact
version that Helm would take now; the range stays as a comment:

```yaml
dependencies:
  - name: redis
    version: ~18.1
    repository: https://charts.bitnami.com/bitnami
# →
  - name: redis
    version: 18.1.6  # ~18.1
    repository: https://charts.bitnami.com/bitnami
```

Helm accepts no digest there, so nothing notices a repository that replaces
the chart behind a version.

- **Where versions come from.** `https://` and `http://`: the repository's
  `index.yaml`, read once per run. `oci://`: the registry's tag list, with the
  [logins](#per-host-logins) of images. `@name` and `alias:name`: the URL in
  `plugins.helm.aliases` of the repository file or a group file.
- **Exact versions** (`1.2.7`, `v1.2.7`, `=1.2.7`) are `ok` without a request.
  With `https`, `1.2` is a range for Helm; with `oci://` it is the tag `1.2`.
- **Ranges** follow Helm 3.19 and later. Older versions differ only in ranges
  that name a prerelease, such as `>=1.0.0-0 <2.0.0`.
- **`--update`** takes the newest version inside the range in the comment.
  Without such a comment, or with one that the current version does not match,
  it stays inside the major version (`--update-major` crosses it). The
  [release age guard](#release-age-guard) uses the dates of `index.yaml`; tag
  lists have none. It guards updates only: the first pin of a range takes what
  Helm would take now, however recently it was published.
- **Run Helm afterwards.** The report names the command
  (`follow-up: helm dependency update charts/app`). Until it ran,
  `helm dependency build` fails with `out of sync`. pin-toolkit neither reads
  nor writes `Chart.lock`: the pin is the highest match, not the locked
  version, so review the `Chart.lock` diff.
- **Quote versions with two parts.** Helm reads an unquoted `1.10` as the number
  1.1. Such a version is `skipped (unquoted number; quote the version)`.
- **Build metadata.** On `https` repositories Helm ignores it when it looks a
  version up, so `1.2.7+b1` names no unique build.
- **Vendored charts** (`charts/redis/Chart.yaml`) are read too. Leave them out
  with `files` or `ignore`, or switch the kind off with
  `--pin helm:chart-dependency=off`.

**Private repositories.** Bind the login in the
[global config file](#global-config-file); a repository file cannot:

```toml
[hosts."charts.example.com"]
kind = "helm-repo"
username-env = "CHARTS_USER"
password-env = "CHARTS_PASSWORD"
```

The login goes to exactly this host and port, over https only. An `http://`
repository on a host with such a binding is `unresolved` without a request. A
host has one `[hosts]` entry of one kind, so a `helm-repo` login cannot stand
next to a `gitlab` token or an `oci` `ca-file` for the same host. For a private
CA use `SSL_CERT_FILE` (see [TLS trust](#tls-trust)).

**Limits of `index.yaml`.** At most `limits.response-mib` unpacked, 200 000
versions, and 30 s of parsing. Repositories are parsed one after the other, so
each hostile one can cost a run up to 30 s; the time limit of the CI job is the
only limit for all of them.

**Skipped rows** send no request:

| Reason | When |
|---|---|
| `local chart` | no `repository`, or `file://…` |
| `unknown alias` | `@name` or `alias:name` that `plugins.helm.aliases` does not have |
| `unsupported repository URL` | another scheme (`git+https://…`), a query or a fragment |
| `repository URL must not contain credentials` | `https://user:password@…`; use a `[hosts]` binding |
| `existing comment; pinning would lose constraint ~1.2` | the line of a range has a comment, so the range has no place |
| `several versions on one line`, `no safe place for comment` | flow style where the comment would be ambiguous, or would end up inside the braces |
| `unquoted number; quote the version` | see above |
| `escaped or multi-line version` | the version is not written as it reads |
| `no name`, `no version`, `unparseable version`, `unparseable reference` | Helm would refuse it too, or the name is not one plain chart name |
| `templated`, `anchored value`, `merge key`, `alias or tag`, `duplicate key` | as for values images; `duplicate key` also for two `dependencies` lists |

**Not reported.** Helm also accepts other spellings of the keys (`Dependencies:`,
`Version:`) and a `<<` at the top of the file that brings `dependencies`. Such
dependencies get no row, or `no version`: a green `--check` does not cover them.

## Plugin: github-actions

Known plugin id, **not built yet**: `pin-toolkit github-actions` exits
`2` with `plugin github-actions not in this build`. Its config table is
accepted and validated; planned kinds: `action`, `docker-action`,
`container`.

## Tests

- `scripts/nix-check.sh` — the Nix gate: refuses any untracked file in the repository
  (Nix sees tracked files only), then `nix flake check -L` (builds and runs the
  checks for the current system) and `nix flake check --no-build --all-systems`
  (evaluates the other systems). CI's `nix` job runs the same checks on
  Linux and macOS runners; `advisories` runs `cargo deny check advisories`.
- `scripts/gate.sh` — the repository gate, run before every commit: the
  whole test suite with all features (`INSTA_UPDATE=no`, snapshots must
  match), `cargo fmt --check`, clippy `-D warnings` (workspace, the
  pin-core feature matrix, pin-toolkit `--no-default-features`), the
  pin-toolkit tests without plugins, the D38 checks (`cargo check -p
  pin-gitlab-ci -p pin-toolkit` and a `cargo tree` check that no normal
  dependency enables pin-core's `test-support`; `cargo tree` failing is a
  failure too) and `RUSTDOCFLAGS=-D warnings cargo doc`. Every cargo call
  is `--locked`. The tests must not leave `*.snap.new` files or change
  anything under `crates/` (compared with the state before them, so the
  gate also runs on uncommitted work). It uses the `cargo` on `PATH`;
  logs go to `.tmp/gate-*.log`.
- `cargo test --workspace --all-features` — unit, mock-registry and
  end-to-end tests. Always runs without network, registry credentials, or
  external tools. pin-toolkit's own tests (`crates/pin-toolkit/tests/`):
  `cli.rs`, `config_layers.rs`, `run.rs`, `exit_codes.rs` (the exit-code
  table), `credentials.rs` (tokens on the wire, wiremock), `aliases.rs`
  (argv[0] aliases through the real binary, unix), `fixture_snapshots.rs`
  (human + JSON snapshots over the gitlab-ci fixtures), `tls.rs`
  (`ca-file` and `SSL_CERT_FILE` against a TLS registry and a TLS GitLab
  API with a test CA made by rcgen). pin-core's `tests/tls.rs` covers the
  TLS trust rules (roots, per-host CA, redirects, a token realm on another
  host) offline the same way.
- `sh ci/smoke/smoke.sh [OUT_DIR]` — the GitLab smoke (needs network: gitlab.com,
  ECR Public): pins a copy of `ci/smoke/pins.yml` with `pin-toolkit` on `PATH`
  (`PATH=$PWD/target/debug:$PATH sh ci/smoke/smoke.sh .tmp/smoke`), asserts five
  pins and a clean second `--check`. Set `CI_COMMIT_BRANCH` and `CI_COMMIT_SHA` to
  also assert the `main` pin against that commit.
- `PIN_CI_LIVE=1 cargo test -p pin-toolkit --test live` — opt-in live smoke
  of the real binary: pins `alpine:3.20` from Docker Hub, then `--check`
  exits `0`.
- `PIN_CI_LIVE=1 cargo test -p pin-gitlab-ci --test live` — opt-in live tests against real
  registries: Docker Hub digest resolution for `alpine:3.20` /
  `ubuntu:24.04` plus a full `--update --update-major` run whose tag
  choice is checked against an independent `list_tags` +
  `pick_latest_stable` recomputation and whose digests are checked
  against `crane digest` (a second run must change nothing); a guarded
  `--update --min-age-days 14` run on `alpine:3.19` that must update to a
  ≥ 14-days-old 3.x stable tag (learned live, not frozen) and pin its
  digest, cross-checked against the real Hub push timestamps and `crane
  digest` (skips with a hint when `crane` is missing); ECR public
  anonymous resolution of `public.ecr.aws/nginx/nginx:latest`,
  cross-checked against `crane digest` (skips with a hint when `crane`
  is missing); and a GHCR public-package resolution gated on
  `GITHUB_TOKEN` (skips with a hint otherwise), likewise cross-checked
  against `crane digest`.
- `PIN_CI_LIVE=1 cargo test -p pin-core --all-features --test live_gitlab` — opt-in
  live GitLab ref resolution against gitlab.com (cross-checked with `git ls-remote`).
- `cargo test --release -p pin-core --all-features --test live_helm -- --ignored --nocapture`
  — opt-in: the `index.yaml` files of eight public chart repositories parse (needs `curl`).
- `nix shell nixpkgs#kubernetes-helm -c cargo test --release -p pin-helm --all-features --test live_deps -- --ignored --nocapture`
  — opt-in: our pins equal what `helm dependency update` locks, before and after the edit.
- `PIN_CI_ORACLE=1 cargo test -p pin-gitlab-ci --test oracle` — opt-in differential tests
  against the old pipeline, which runs `pin-ci-images.sh` as-is on a temp
  checkout:
  - M1 (pin-only): the new tool must pin exactly the same
    `name@sha256:...` digests the old pipeline wrote.
  - M2 (`--update --update-major` vs. the old pipeline, which bumps tags by
    default): per original reference position (line + repo), equal tags
    need byte-identical digests; a differing tag passes only as the
    age-explained divergence — both tags parse-stable-compatible and the
    new tool's strictly greater, AND the real Hub push timestamps show the
    old pick ≥ 14 days old while the new pick is younger (renovate's
    `minimumReleaseAge: 14d`) — with both digests sanity-checked via
    `crane digest`. A missing Hub timestamp fails loudly (a data bug,
    never a silent pass); anything else fails.

  Both require `renovate`, `crane`, `python3` and `git` on `PATH` (and
  outbound network); without the env flag or the tools they print a SKIP
  notice and pass.

The pin-gitlab-ci live and oracle tests drive the plugin through a test
helper (`crates/pin-gitlab-ci/tests/common/driver.rs`, the former `pin-ci`
driver), not through the binary.

## Old pipeline

`pin-ci-images.sh`, `extract-docker-pins.py`, and `config.js` are kept
unmodified at the repo root and serve as the correctness oracle (see
`PIN_CI_ORACLE=1` above). Their retirement is a later decision.

## License

MIT OR Apache-2.0 — see [LICENSE](LICENSE).
