# M8c design: helmfile releases

Status: approved by the owner (2026-12-25; direct `oci://` charts get a digest by default). This is a design, not a plan: no tasks, no tests yet.
Date: 2026-12-25. Decisions: D770–D789. Builds on M8b (`docs/plans/m8b-helm-deps.md` on branch `m8b-plan`, approved, not
built yet); M8c starts after M8b is merged.
Spec: `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §4 H3/H4, §6.9 (masking), §10 row M8c, D21–D23, D30, D120, D141.

## 1. Goal

A helmfile lists the Helm charts that a cluster runs. `version: ~1.2` there lets every deployment take another chart.
After M8c, pin-toolkit writes the exact version, as M8b does for Chart.yaml, and it also reads `.gotmpl` helmfiles without
running their templates.

```yaml
repositories:
  - name: bitnami
    url: https://charts.bitnami.com/bitnami
releases:
  - name: cache
    chart: bitnami/redis
    version: ~1.2          # becomes: version: 1.2.7  # ~1.2
```

Words used here. **Release**: an item of `releases:`. **Release template**: an entry of `templates:` that releases inherit.
**Repository entry**: an item of `repositories:`. **Direct OCI chart**: `chart: oci://…`. **Lock file**: `helmfile.lock`,
written by `helmfile deps`.

## 2. Scope

In scope:
- The kind `helmfile-release`: `version` next to `chart` in `releases[]` and `templates.<name>`, in every document of the file.
- Charts from `https`/`http` repositories, from repository entries with `oci: true`, and direct OCI charts.
- Pinning, `--check`, `--update` and `--update-major`, with the M8b rules.
- `.gotmpl` files, read by masking.
- The option `plugins.helm.helmfile.oci-digest` (removed by D120 until this milestone).

Not in scope (the README will list these):
- Writing a lock file, or running `helmfile` or `helm`.
- Rendering templates, or following versions into environment values (`version: {{ .Values.redis.version }}`).
- Reading other files to complete one file: `bases:`, `helmfiles:`, `readFile`, `inherits:`.
- Pinning remote helmfiles or git charts (`git::https://…?ref=main`).
- Adding a `version:` line to a release that has none (D783).
- `releases[].dependencies[]`, and container images in the inline `values:` of a release (D770, D789).

## 3. What helmfile really does

Checked on 2026-12-25. "Run" means tried with helmfile 1.8.0 and Helm 4.3.2 (nixpkgs) against a local chart repository and a
local OCI registry. "Read" means read in the source of v1.9.0, the latest release (2026-12-11).

| Fact | How | Consequence |
|---|---|---|
| Default files: `helmfile.yaml`, `helmfile.yaml.gotmpl`, or `helmfile.d/*.y*ml{,.gotmpl}`, direct children only | read, `pkg/app/app.go` `findDesiredStateFiles` | D771 |
| Only `.gotmpl` files are rendered as a whole (or all, with `HELMFILE_RENDER_YAML=true`). In every file the release fields `name`, `chart`, `namespace` and `version` are rendered again | read, `desired_state_file_loader.go`, `release.go` | `{{` is masked in all helmfiles |
| The file is split at `---`, and the parts are merged. A later `repositories:` list replaces an earlier one | run: the second URL won | D776 |
| An unquoted `version: 1.10` keeps its text. It gave chart 1.10.3; `1.2` gave 1.2.7 | run | the number rule of M8b (D747) must not apply, D778 |
| A key written in the release wins over `<<: *x`, in either order, and over `inherit:` | run | D780 |
| A release without a version takes the template's version, also when it names another chart | run | D781 |
| Without a version, the newest chart is deployed | run: 1.10.3 | D783 |
| With a lock file, the locked version is deployed. If no locked version satisfies `version:`, every command that uses charts stops: `no resolved dependency found for "redis", running "helmfile deps" may resolve the issue` | run | D779, D786 |
| Direct OCI charts are never in the lock file | run and read, `resolveRemoteChart` | a digest is their only strong pin |
| Direct OCI chart, `version: 1.2.7@sha256:…`: pulled by digest. The version is **not** compared: a digest of 1.2.5 deployed 1.2.5 | run | D785 |
| The same text on a chart from a repository entry with `oci: true` renders, but `helmfile deps` fails (`improper constraint`), and with a lock file every command fails | run on 1.8.0; the code is unchanged in v1.9.0 | D784 |
| The digest form came with PR #2398; the first release with it is v1.3.0 (2026-02-19) | `git tag --contains 5c43fa6` | D784 |
| `{{- "x" }}` on the next line removes the line break before it. `version: 1.2.7` became `1.2.7-rc.1`; after a comment, the text was swallowed by the comment | run | D782 |
| The docs recommend ``chart: stable/{{`{{ .Release.Name }}`}}`` and `{{ readFile "common.yaml" }}` with `<<: *metricbeat` from that file | `docs/writing-helmfile.md` | D774, D775 |

Renovate's `helmfile` manager reads the same two places (`releases`, `templates`), drops the templates, and skips unknown
repositories. It treats `version` as a plain version, so it cannot update one that carries a digest (read in its `extract.ts`).

## 4. What gets pinned and written

`https://r/x` holds redis 1.2.5, 1.2.7, 1.9.0. `r` is a repository entry for it, `o` one with `oci: true`.

| Written | Result |
|---|---|
| `chart: r/redis`, `version: ~1.2` | `version: 1.2.7  # ~1.2` |
| `chart: r/redis`, `version: 1.2.7` | `ok`, no request |
| `chart: o/redis`, `version: ~1.2` | `version: 1.2.7  # ~1.2`, versions from the registry's tag list |
| `chart: oci://h/p/redis`, `version: ~1.2`, option off | the same |
| `chart: oci://h/p/redis`, `version: ~1.2`, option on | `version: 1.2.7@sha256:<digest>  # ~1.2` |
| `chart: oci://h/p/redis`, `version: 1.2.7`, option on | `version: 1.2.7@sha256:<digest>` |
| `version: 1.2.5  # ~1.2` with `--update` | `version: 1.2.7  # ~1.2` |

Only the version token and its comment change; every other byte stays. A second run changes nothing. After an edit to a chart
from a repository entry, the report shows the follow-up command (D786).

## 5. When nothing is written

A `skipped` row does not change the exit code. `unresolved` gives exit 1, a file error exit 2, as today.

| Case | Row |
|---|---|
| `{{ … }}` in chart or version | skipped `templated` |
| no version, nothing to inherit it from | skipped `no version` |
| version or chart comes from a template or `<<` | skipped `version comes from a template` / `chart comes from a template` |
| a local path, or a chart without `/` | skipped `local chart` |
| the name before `/` is not known | skipped `unknown repository or local chart` |
| two different entries with one repository name, for example under `if`/`else` | skipped `several repositories with this name` |
| the repository URL is templated and no alias is configured | skipped `repository URL is templated` |
| git, S3 or other sources; a URL with a login, query or fragment | skipped, with the M8b texts |
| a version or digest in the chart URL (`oci://h/c:1.2.7`) | skipped `version in the chart URL` |
| a range with an existing comment, or no safe place for the comment | skipped, as in M8b (D30, D782) |
| a release template whose version may reach another chart | skipped `shared template` (D781) |
| a `.gotmpl` file that is not YAML before rendering | one skipped row for the file, with the line (D775) |
| repository not reachable, login needed, no matching version | unresolved, exit 1; the other rows are still written |
| a `.yaml` helmfile that is not valid YAML | file error, exit 2; the other files are still written |

## 6. Scenarios

1. Given a helmfile with `r/redis` and `~1.2`, when pin-toolkit runs, then the version line reads `1.2.7  # ~1.2`, the rest of
   the file is byte-equal, and the exit code is 0.
2. Given the output of scenario 1, when pin-toolkit runs again, then the diff is empty and no request is made.
3. Given the input of scenario 1, when `--check` runs, then the exit code is 1 and the file is unchanged.
4. Given a `helmfile.yaml.gotmpl` with a release inside `{{ if }}`, when pin-toolkit runs, then that release is pinned, and
   helmfile renders both files to the same state except for that version.
5. Refusal: given a helmfile with `{{ exec "touch" (list "x") }}`, when pin-toolkit runs, then no file `x` exists.
6. Refusal: given a repository entry with `username` and `password`, when its index is fetched, then the request carries no
   login, and no output contains either value.
7. Refusal: given `oci-digest = true` and a chart from an `oci: true` entry, when pin-toolkit runs, then no digest is written.
8. Given a lock file with 1.2.5, when `~1.2` is pinned to 1.2.7 and the follow-up command has run, then `helmfile template`
   renders 1.2.7.

Acceptance in one property: for every file that we change, helmfile accepts the result, and it selects exactly the version
that we wrote.

## 7. Security

1. **Nothing from a helmfile is executed.** Templates can call `exec`, `readFile` or read secrets. pin-toolkit only blanks them
   out. It never runs `helmfile` or `helm` (D773).
2. **No credentials from the repository.** `username`, `password`, `certFile`, `keyFile`, `registryConfig` and the
   `<NAME>_PASSWORD` variables are not read. Logins come only from the global `[hosts]` table and the registry logins (D787).
3. **No weaker TLS.** `skipTLSVerify`, `plainHttp` and `caFile` of a helmfile are ignored.
4. **No secrets in the output.** A repository URL is shown only after M8b's URL check accepted it (D737).
5. **Hostile servers.** Index size, version count, redirects and timeouts keep the M8b limits; one download per repository and run.
6. **Written text** is a parsed version, a checked `sha256:` digest and the user's own range, never other remote text.
7. A helmfile chooses which hosts are contacted, as image references and Chart.yaml do today.
8. **The version next to a digest is only a label for helmfile.** pin-toolkit writes both from one lookup and checks the pair on
   every run (D785).

## 8. Decisions

| # | Choice | Why | Rejected |
|---|---|---|---|
| D770 | One kind, `helmfile-release`: `releases[]` and `templates.<name>`, every document. `releases[].dependencies[]` is left out | spec H4; Renovate reads the same two places | dependencies now: they go through another tool (chartify) whose rules are unchecked |
| D771 | Default files: `helmfile.yaml` and `helmfile.yml` at any depth, direct children of a `helmfile.d/` with `.yaml` or `.yml`, and each with `.gotmpl` | what helmfile loads; `.yml` is used with `-f` | the spec's `helmfile.d/**`: it also catches values files in subdirectories |
| D772 | The name decides which reader a file gets. Values names stay with the values reader. Another name (from `files` or the command line) is a helmfile if its root has a `releases` list | sub-helmfiles have free names; no M8a behaviour changes | content only: a values file could change its reader after an edit |
| D773 | Never render, never run helmfile | rendering means `exec` and secrets; it also loses the byte positions | `helmfile build`: needs the tool, the environment and trust in the repository |
| D774 | The mask understands Go strings, raw strings and comments, so ``{{`{{ .Release.Name }}`}}`` is one template. Without a proper end, today's rule (first `}}`) applies | the helmfile docs recommend this form; as a whole value it breaks the parse today | a full template parser: far larger, same result |
| D775 | A `.gotmpl` file that does not parse after masking gives one visible `skipped` row. A `.yaml` file stays an error (exit 2) | such files are valid, for example with the documented `readFile` pattern; exit 2 would fail every run of a correct project | exit 2 for both; silence: hides unread files |
| D776 | Repository name: an entry in the same file, if all entries with that name agree; else `plugins.helm.aliases` (also when the entry's URL is templated); else skipped | one file at a time, as everywhere; the alias table already maps names to URLs | follow `bases:` and parent files: needs rendering and a file graph; take the last entry: wrong under `if`/`else` |
| D777 | A chart from an `oci: true` entry is `<url>/<rest of the name>`; the URL has no scheme. Direct charts use the M7 reference type | helmfile's own rule | — |
| D778 | A version is read as text; the "unquoted number" skip (D747) is off for helmfiles | helmfile keeps the text, Helm's Chart.yaml loader does not (run) | same rule for both: skips correct versions |
| D779 | Version choice, comment, `--update` and age rules are those of M8b. The lock file is not read | the owner's answer for `Chart.lock` (2026-12-24): the newest match wins; one rule for both files | the locked version: contradicts that answer |
| D780 | A release with its own `chart` and `version` is pinned even if it has `<<` or `inherit` | its own keys win (run); M8b's `merge key` skip would skip the most common helmfile style | keep the M8b skip |
| D781 | Release templates are pinned like releases. If any release in the file has its own `chart`, no `version`, and inherits something, ranges in templates are skipped | an exact version of chart A must not reach chart B | trace each inheritance: more code for a rare case |
| D782 | No comment is inserted if the next template starts with `{{-` and prints text, or trims on both sides → `no safe place for comment`. Control lines such as `{{- if … }}` with a line break after them are fine | the comment would swallow the printed text (run) | ignore it: silently changes the version |
| D783 | A release without a version is reported as `no version`; nothing is inserted | same as M8b; the version can come from a template in another file | insert a `version:` line: a new kind of edit; candidate for later |
| D784 | `plugins.helm.helmfile.oci-digest` (bool, repository file only, as `values.tag-digest`) adds digests to **direct** OCI charts only. Default: on (owner, 2026-12-25; §11) | with an `oci: true` entry the digest breaks `helmfile deps` and every locked run (run) | digest for both forms, as spec H4 reads: breaks working projects |
| D785 | A version that already has a digest is checked and re-pinned with the M7 rules (moved tags included), whatever the option says. `--update` changes version and digest together | as D142; helmfile itself does not compare the two | leave them alone: a wrong pair stays unseen |
| D786 | Follow-up after an edit to a chart from a repository entry: `helmfile -f <file> deps  # only if you use a lock file`, path quoted as in D745. Direct OCI charts: none | a stale lock stops every command (run); without a lock file the command would create one | always without the remark; look for the lock file: the plugin sees one file only |
| D787 | Login, certificate and TLS fields of a repository entry are ignored | a repository must not choose logins or weaken TLS (D738) | use them: secrets from repository files |
| D788 | On by default, with a README entry "Behaviour changes (M8c)" and the usual opt-outs | as M8a and M8b | opt-in: unpinned releases stay unseen |
| D789 | Reuse M8b's constraint, repository, choice and follow-up code; images in inline `values:` are not read | one rule set; two kinds in one file need their own design | a separate helmfile resolver; images now |

Changes to the spec text that follow from this: H4 (digest for direct OCI charts only, D784), the helmfile globs (D771), and
§6.9 (the mask, D774; unreadable `.gotmpl`, D775).

## 9. Size

About **450 lines of production code and 800 lines of tests, 14–16 tasks**: size M, as spec §10 says, and under half of M8b
(about 1000 and 1700 lines, 34 tasks). No new dependency. This is an estimate by comparison with M8b; nothing was prototyped.

| Part | Lines |
|---|---|
| Finding releases, templates and repository entries; skips | 170 |
| File kinds, globs, unreadable `.gotmpl` | 50 |
| Mask with Go strings | 40 |
| Comment check for `{{-` | 40 |
| Choice and writing, on top of M8b; digest form | 100 |
| Option, follow-up | 50 |

## 10. Assumptions and risks

- M8b is built as planned. If its internal names or texts change, §5 follows them. M8b should let the caller switch the
  number check off (D778); that is cheaper than changing it later.
- A release template can be used from another file (`readFile`, `inherits:`) that sets another chart. We cannot see that, so
  the guard of D781 covers one file only. Mitigation: README; the wrong version fails at deployment unless that chart has it too.
- "It ran and pinned nothing": with versions in environment values or repositories in a base file, most rows are skipped.
  Mitigation: each row says why; the README shows the alias table as the fix for repositories.
- A local directory named like a repository entry (`r/redis` on disk) was not tested.
- Agreement with helmfile was run on 1.8.0 only. The build should repeat the lab of §3 as a manual test with the then-current
  release, including the digest form and a lock file.
- Helm takes an index entry that is written exactly `1.2` before it reads `1.2` as a range. M8b does not. Rare; same result with a lock file.

## 11. Open questions

**For the owner: 1. Should checksums be written for direct OCI charts by default?**
The spec says off, because helmfile's support was "too new to verify" (D23). It is verified now (§3).
- *Recommended: on.* It is the project's main rule (an immutable id where possible), these charts have no lock file, and CI
  scripts (`helm-oci`) and image tags in values files already work this way. Price: helmfile older than v1.3.0 (February 2026)
  cannot use such a line, and Renovate can no longer update it; `--update` can.
- *Alternative: off, as in the spec.* Only the exact version is written; a registry could still serve other content for it.
Both cost the same to build.

**Owner's decision (2026-12-25): yes.** Direct `oci://` charts get a digest by default.

**Answered here:**

| Question | Answer | Basis |
|---|---|---|
| Does `helmfile.lock` decide the version? | No | owner's answer for `Chart.lock`, D779 |
| Is masking enough for `.gotmpl`, or is a template parser needed? | Masking is enough with the string rule; the rest is reported | D774, D775 |
| Should an unreadable `.gotmpl` fail the run? | No, a visible skipped row | D775 |
| Where do repository URLs come from? | Same file, then aliases | D776 |
| Are partial numbers like `1.10` safe? | Yes in helmfiles | run, D778 |
| Which helmfile release has the digest form? | v1.3.0 | D784 |
