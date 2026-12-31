# M9 design record: the `github-actions` plugin

Status: draft of 2026-12-25; the overview is the last section of this file (meant for
`.superpowers/sdd/2026-12-25-m9/overview.md`).
**Owner's decisions (2026-12-25):** all three parts are built (D790); the comment holds the exact version (D800); the
`GITHUB_TOKEN`/`ghcr.io` fix (§7, T5) comes with M9.
Scope source: main spec `docs/superpowers/specs/2026-11-09-pin-toolkit-design.md` §4 rows A1–A3 and §10 row M9
("github-actions plugin (A1–A3), `GitHubClient` (pin-core feature `github`)").
Decision numbers: D790–D829 (used: D790–D828). The owner took **D790** and **D800** (§12).

## 1. Goal

After M9 a user runs `pin-toolkit` in a repository with GitHub workflows, and every reference to outside code there is
either written as an immutable id or reported with the reason why not:

```yaml
- uses: actions/checkout@v6            # before
- uses: actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803  # v6.1.0      (after)
- uses: docker://alpine:3.20           # before
- uses: docker://alpine:3.20@sha256:…  # after (the version stays inline)
```

**Why.** Tags can be moved. In March 2026 an attacker force-pushed 76 of 77 version tags of
`aquasecurity/trivy-action` to malware ([CVE-2026-33634](https://nvd.nist.gov/vuln/detail/cve-2026-33634)).
Workflows that named a tag ran it.

## 2. What changed since the spec: GitHub's lockfile

The spec dates from 2026-11-09 and does not mention that GitHub made
[workflow lockfiles](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles) generally
available on 2026-10-28. The file `.github/workflows/actions.lock` is written by GitHub's own tool `gh actions-lock`.
It records one commit per action, including the actions that an action uses itself. Workflow files keep readable tags.
GitHub's docs say that for repositories that adopt a lockfile, SHA pinning in the workflow file "is no longer necessary".

| Reference | GitHub lockfile | pin-toolkit M9 |
|---|---|---|
| `uses: o/r@v4` in a step | yes | yes, if the workflow is not in the lockfile |
| actions used *inside* an action (transitive) | yes | no (D828) |
| reusable workflow (`jobs.<id>.uses`) | no: "reference it by its full commit SHA" | yes |
| `docker://`, `container:`, `services:` images | no: "not the container images" | yes |
| `uses:` inside your own published `action.yml` | no effect for other repositories | yes |
| GitHub Enterprise Server | not supported | not supported (D812) |

Two consequences:

- **M9 is still useful, but no longer unique for action steps.** That is a value question for the owner (D790).
- **Rewriting a locked line breaks the workflow.** GitHub looks an action up "by the SHA as written"
  ([troubleshooting](https://github.com/github/gh-actions-lock/blob/main/docs/troubleshooting.md)), so a tag changed to a
  SHA has no lockfile entry. The plugin must therefore read the lockfile (D813–D815).

## 3. Scope: three parts that ship separately

| Part | Content | New risk | Size (production / test lines) |
|---|---|---|---|
| **M9a** images | crate `pin-github-actions`, file discovery, kinds `docker-action` (A2) and `container` (A3), README | none: existing registry client and logins | ≈ 450 / 900 |
| **M9b** actions | `GitHubClient`, kind `action` (A1), token rule, lockfile rule, moved-tag check | first use of `GITHUB_TOKEN` against github.com | ≈ 1000 / 1900 |
| **M9c** updates | `--update` for actions, release age from GitHub releases | REST rate limit | ≈ 270 / 700 |

Order: M9a → M9b → M9c. Each part ends in a releasable state. After M9a an action row does not exist yet, and the README says so.
The sizes are estimates from finished milestones (M7: ≈ 780 / 2000 planned lines, M8a: ≈ 630 production, M4b-2: ≈ 330
production). The spec's size "M" fits each of M9a and M9c. M9b is larger, and the whole is "L".

**Position.** The order in spec D34 stays: M8b, M8c, then M9. M9a depends on neither of them, so the owner can move it forward.
M9b must start from a `main` that contains the redirect fix D761 (it does since a550f18f).

### Non-goals

- Writing or updating `actions.lock` (`gh actions-lock` owns it, as Helm owns `Chart.lock`, D22).
- Actions inside other people's actions (D828).
- GitHub Enterprise Server and `*.ghe.com` (D812). Possible later part M9d, on request only.
- Forgejo and Gitea workflows, `workflow-templates/`, values that come from a `matrix`.
- Judging whether an action is trustworthy, or proving that a commit without a version comment belongs to the repository (D818).
- Pull requests or scheduled runs.

### Vocabulary

| Term | Meaning |
|---|---|
| action reference | the value of `uses:` that names a GitHub repository, for steps and for reusable workflows |
| version comment | the one word after `#` on a pinned line, e.g. `# v6.1.0` (existing term, D75) |
| exact / floating version | at least three numbers (`v6.1.0`) / fewer (`v6`) or a branch (existing terms, §6.10) |
| narrowing | writing the exact version that has the same commit as the floating one (GitHub's word, too) |
| locked workflow | a workflow listed under `workflows:` in `.github/workflows/actions.lock` |
| impostor commit | a commit that exists only in a fork but can be fetched under the original repository's name |

## 4. What is found (M9a, M9b)

Files: `.github/workflows/*.yml|yaml` at the repository root, and `**/action.yml|yaml`.
Only these positions count; a key called `uses` or `image` anywhere else is not a reference (D793).

| Position | Kind | Part |
|---|---|---|
| `jobs.*.steps[*].uses`, also inside `parallel:` groups | `action`, or `docker-action` for `docker://…` | b / a |
| `jobs.*.uses` (reusable workflow) | `action` | b |
| `runs.steps[*].uses` in an action file | `action`, or `docker-action` | b / a |
| `runs.image: docker://…` in an action file | `docker-action` | a |
| `jobs.*.container` and `jobs.*.services.*`, as text or as a map with `image:`; an optional `docker://` in front is accepted, as the runner does | `container` | a |

Not a reference (no row): `runs.image: Dockerfile`, an empty service image (GitHub then starts no service).

| Written | Row |
|---|---|
| `./path`, `$/path` | `skipped (local reference)` |
| contains `${{ … }}` | `skipped (expression)` |
| no `@ref`, or not a valid owner/repository name | `skipped (unparseable reference)` |
| the value itself carries a YAML anchor or is an alias | `skipped (anchored value)` (as D152) |

An anchor on a whole step or job is fine: the reference is edited once, where it is written.

## 5. Pinning format (M9b)

1. `uses: o/r[/path]@<ref>` becomes `uses: o/r[/path]@<40-hex commit>  # <version>`. Quotes, path and all other bytes stay.
2. `<version>` is the exact version if one exists, else the text that was written (D800):

   | Written | Tags at that commit | Result |
   |---|---|---|
   | `@v6` | `v6`, `v6.1.0` | `@d23441a4…  # v6.1.0` |
   | `@v6.1.0` | `v6`, `v6.1.0` | `@d23441a4…  # v6.1.0` |
   | `@v1` | `v1` only | `@…  # v1` |
   | `@main` | any | `@…  # main` |

3. A tag wins over a branch with the same name, as GitHub documents for reusable workflows.
4. An already pinned line with a version comment is checked against GitHub in every run (existing rule D75). Its comment is
   not rewritten. A pinned line without a version comment is `ok` and causes no request.
5. A comment counts as a version only if it could be a Git ref name. `# ratchet:actions/checkout@v4` cannot (it has a `:`),
   so such a line is `ok`, not an error.
6. Images follow the existing image rule C1 without change, with the `docker://` prefix kept.

**Why narrow?** With `# v6`, every later plain run follows the tag `v6` and writes a new commit without a warning, because
moving is normal for floating tags (D82). With `# v6.1.0` the commit stays until `--update`, and a moved tag stops the run.

## 6. Looking up a version (M9b)

The client asks GitHub's **Git endpoint** (`https://github.com/<o>/<r>/…/git-upload-pack`, protocol version 2, `ls-refs`),
not the REST API (D803). One repository costs two small requests per run and returns every tag with its commit.
A branch is asked for only when no tag has the name.

| | Git endpoint (chosen) | REST `GET /repos/{o}/{r}/commits/{ref}` |
|---|---|---|
| Without a token | no published number; not part of the REST budget | [60 requests per hour per IP address](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) |
| Narrowing `v6` → `v6.1.0` | same answer | extra tag-list pages (`github/codeql-action`: 7) |
| Annotated tags | commit is delivered with the tag (`peel`) | commit is delivered |
| Size for `actions/checkout` | 68 refs, 4.4 KB | one commit per request |
| Release dates | none | yes, so M9c uses REST for dates only |

Checked live on 2026-12-25: both ways give the same commit for `actions/checkout@v6`. In a few minutes of research the
anonymous REST budget of this machine's address fell from 36 to 8. A repository with 20 actions would use it up in three runs.

## 7. Trust and token rules (M9b)

**Threats considered:** a pull request that edits workflow files; a hostile or hijacked action repository; a server answer
that tries to redirect a login; a runner whose token belongs to another GitHub.

| # | Rule |
|---|---|
| T1 | The plugin contacts only `https://github.com` and `https://api.github.com` for action references. Both are fixed in the program. No workflow file, repository config or variable (`GITHUB_API_URL`, `GITHUB_SERVER_URL`) can name another host (D806). |
| T2 | Owner and repository must match `[A-Za-z0-9._-]+` and must not be `.` or `..`. So a file cannot smuggle a host, login, query or path into the address (D807). |
| T3 | The first request is always anonymous. `GITHUB_TOKEN` is sent only after GitHub refused the anonymous request (D808). |
| T4 | `GITHUB_TOKEN` goes to `github.com`, `api.github.com` and, as today, `ghcr.io`. No other token source is read (D809). |
| T5 | If `GITHUB_SERVER_URL` is set and is not `https://github.com`, the token belongs to another GitHub. It is then sent to none of the three hosts (D810). |
| T6 | Redirects: only within the same origin; the `POST` follows none. A login never moves to another host. This reuses the rules of D71 and D761 and adds no new one (D811). |
| T7 | Files are data. Nothing from a workflow, action or lockfile is executed, and no local action is run. |
| T8 | Answers are untrusted: size cap (`limits.response-mib`), strict parser, commits must be 40 hex digits, tag names are checked before they are written into a file, and no server text appears in messages (D821). |

A read-only token is enough: a fine-grained token with *Contents: read* on the private repositories, or none at all for public actions.

**Existing gap found.** Today `GITHUB_TOKEN` is sent to `ghcr.io` in every environment
(`crates/pin-core/src/oci/registry.rs`, `Creds::load`). On a GitHub Enterprise Server runner this can hand that server's
token to github.com's registry. T5 closes it in M9b. It is independent of M9, so it can also be fixed earlier.

**Image references** in workflow files keep today's registry rules: an unknown registry named in a file is contacted
anonymously, and logins go only to the hosts they are bound to (§7.3 of the spec).

**Limits the README must state**

- A commit without a version comment is reported `ok` without a check. A reviewer has to look at it (D818).
- A pin protects against moved tags, not against a version that was malicious from the start.
- On a developer's machine the tool cannot know that a checkout belongs to a GitHub Enterprise Server. It would look for the
  action on github.com. Switch the kind off there: `--pin github-actions:action=off`.

## 8. Failure behaviour

Nothing is edited for a reference that fails. Other references in the file are still pinned, as today.
`unresolved` gives exit code 1; a file that is not valid YAML gives exit code 2.

| Situation | Row |
|---|---|
| repository missing or private, no token | `unresolved (github.com: o/r not found or private — set GITHUB_TOKEN)` |
| the same with a token | `unresolved (github.com: o/r not found, or the token cannot read it)` |
| neither tag nor branch exists | `unresolved (o/r:v9 not found (no tag or branch))`, with the existing hint if it came from a comment (D85) |
| rate limit (429, or 403 with a rate-limit header) | existing wait rule (at most 60 s in total), once with the token if there is one, then `unresolved (github.com: rate limited …)` |
| network, TLS or malformed answer | `unresolved (…)` with the existing texts |
| exact version now has another commit | `unresolved (tag moved: …)`, existing rule D80; `--accept-moved` after a check |
| floating version now has another commit | `pinned`, existing rule D82; a warning if the old commit is at no tag of the repository (D817) |
| action step in a locked workflow | `skipped (locked by .github/workflows/actions.lock)` |
| lockfile exists but cannot be read | every action row `unresolved (actions.lock: …)`, no action edit in this repository |
| running on another GitHub (T5) | action rows `skipped (GitHub host … is not supported)`; images are still pinned |

## 9. Updates and release age (M9c)

- `--update` moves `# v6.1.0` to the highest stable `v6.x.y`. `--update-major` also allows `v7.0.0`. These are the existing rules.
- With `pin.min-age-days` a candidate's date is the release's `published_at`. GitHub's server sets it. The date of a commit
  is written by its author and can be forged, so it is not used (D824).
- Releases are asked for only if a newer version exists and the age guard is on. A tag without a release has an unknown age,
  and the existing setting `pin.release-age-unknown` decides.
- **Remaining gap:** a tag that is moved *after* its release keeps the old date. The guard does not see that. A pin made
  earlier does (D825).

## 10. Acceptance scenarios

| # | Given | When | Then |
|---|---|---|---|
| 1 (a) | a job with `container: alpine:3.20` and a service map with `image: redis:7` | `pin-toolkit` runs | both values end in `@sha256:…`, every other byte is the same |
| 2 (a) | the file after 1, unchanged registries | it runs again | no write, both rows `ok`, exit 0 |
| 3 (a) | `image: ${{ matrix.image }}` | it runs | `skipped (expression)`, no request |
| 4 (b) | `uses: actions/checkout@v6` and both tags at one commit | it runs without a token | the line gets the commit and `# v6.1.0`; the server saw no `Authorization` header |
| 5 (b) | the line after 4, and `v6` has moved to `v6.2.0` | it runs again | no write, row `ok` |
| 6 (b) | a pinned line `# v6.1.0`, and that tag now has another commit | `--check` runs | `unresolved (tag moved: …)`, exit 1, no write |
| 7 (b) | a workflow listed in `actions.lock` with a step, a reusable workflow and a service image | it runs | the step is skipped and unchanged; the other two are pinned |
| 8 (b) | a token is set, and github.com answers with a redirect to another host | it runs | the other host receives no request; row `unresolved` |
| 9 (b) | `GITHUB_SERVER_URL=https://ghe.example.com` and a token | it runs | no request to github.com or api.github.com; `ghcr.io` gets no token |
| 10 (b) | `uses: https://evil.example/x@v1`, `uses: a@b/c@v1`, `uses: o/..@v1` | it runs | `skipped (unparseable reference)`, no request |
| 11 (c) | `# v6.1.0`, minimum age 7 days, `v6.2.0` published yesterday | `--update` runs | no bump, the reason names the age |
| 12 (all) | any fixture, LF or CRLF | it runs twice | the second run makes no edits |

## 11. Risks

| What could go wrong | Mitigation |
|---|---|
| `--check` turns red after the upgrade because workflows are now read | release note; `[plugins.github-actions] run = false`; rules and `ignore`, as with Helm (D155) |
| GitHub changes the lockfile format (it says `v0.0.3`) | only two fields are read; an unknown shape stops action edits instead of guessing (D815) |
| GitHub limits anonymous Git requests harder (it published no number) | token after refusal (T3); a clear message; a live smoke test next to the existing GitLab one |
| `--check` turns red without a commit when a floating comment (`# v17` in this repository's `ci.yml`) moves | existing rule; README recommends exact comments; new pins are exact (D800) |
| conflicts with the open branches `v1e1d`, `v1e2a`, `m8b-plan`, which touch the same crates | M9 starts after M8c; M9a touches few shared files |
| tests lose their example of a "known, not built" plugin: github-actions was the last one (D149) | first task of M9a: use a build without the feature as the example |

## 12. Decisions

**Needs the owner**

| # | Decision (recommended default) | Why | Rejected |
|---|---|---|---|
| D790 | Build M9 although GitHub has a lockfile, as a complement, and start with M9a | images and reusable workflows are not covered by the lockfile; one tool for GitLab, Helm and GitHub; useful for repositories without a lockfile | drop M9: the images stay unpinned. Only M9a: cheapest, but steps in repositories without a lockfile stay open. Write the lockfile ourselves: a second author for GitHub's file |
| D800 | Narrowing: `@v6` → `# v6.1.0`, if a stable exact tag of the same line has the same commit; the highest one wins | the reader sees the real version; later runs do not follow `v6` silently; a moved tag stops the run. pinact, Dependabot and `gh actions-lock` also prefer the exact version | `# v6` as in spec §4 A1: keeps the original text, but every later plain run moves the commit |

**Settled in this design**

| # | Decision | Why | Rejected |
|---|---|---|---|
| D791 | Parts M9a images, M9b actions, M9c updates, in this order | images need no new client and no token | actions first: the riskiest part would also carry the new crate. All at once: ≈ 1700 lines in one review |
| D792 | Files as in §4; the plugin is on by default | same as Helm (D132, D155); a disabled plugin finds nothing | off by default: users believe they are covered |
| D793 | References are found by their position in the document | `with: {image: …}` or `env: {uses: …}` are ordinary data | by key name, like Helm's `image` rule: wrong edits |
| D794 | The three kinds already reserved in `known.rs`; reusable workflows are `action` | config files that name them stay valid | a fourth kind for reusable workflows: an `ignore` pattern `*/.github/workflows/*` does the same |
| D795 | `./` and `$/` give a `skipped` row | spec §4 A1; nothing is dropped silently | no row, like GitLab `local:` |
| D796 | Expressions are skipped, `matrix` is not followed | the value exists only at run time | resolve simple matrices: that is a second variable project |
| D797 | Images use the existing `pin_inline_image`, also for tagless images | one image rule for all plugins | a rule of its own |
| D798 | Anchor or alias on the value itself → skipped | the same text may be used elsewhere with another meaning (as D152) | edit the anchor |
| D799 | Two spaces before `#` | the tool's existing format; Renovate reads it and Dependabot looks at the end of the comment | one space, as many Actions users write: two formats in one tool |
| D801 | Existing version comments are never narrowed | a second run must make no edits; no change without a cause | narrow on every run |
| D802 | A comment that cannot be a Git ref name is no version comment | lines pinned by ratchet stay `ok` | report them `unresolved` |
| D803 | Git endpoint instead of REST for commits (§6) | works without a token, one lookup per repository | REST: 60 requests per hour. Both with fallback: two paths to test and two error sets |
| D804 | All tags once per repository, a branch only if no tag matches; stored for the run, errors too (D19) | narrowing and updates need the list anyway | one request per reference |
| D805 | The documented two-step exchange (capabilities, then `ls-refs`) | documented by Git; carries redirects and refusals in the first step; shows the hash type | the second step alone: works today, but is not documented |
| D806 | Hosts are constants (T1) | no input can redirect a request or a token | read `GITHUB_API_URL`: a CI file can set it |
| D807 | Strict owner and repository names (T2); the path is never sent | the address cannot be changed from a file | percent-encoding alone |
| D808 | Anonymous first, token after refusal (401; on REST also 403, 404, 429). After a refusal for rate reasons, the rest of the run uses the token | public actions never see a token. Tested: an invalid or expired token makes even public lookups fail with 401 | token always: breaks on expired tokens and exposes it needlessly. Never: private actions impossible |
| D809 | Only `GITHUB_TOKEN`; Git gets it as password of `x-access-token`, REST as Bearer | one name, already documented for `ghcr.io` | `GH_TOKEN`, `gh auth token`, Git credential helpers, `.netrc`: more ways to send the wrong login |
| D810 | Token gate by `GITHUB_SERVER_URL` (T5), also for `ghcr.io` | same idea as D37 for `CI_JOB_TOKEN`; the variable can only take a permission away | trust the variable name alone (today) |
| D811 | Redirect rules `SameOrigin` and `Never` from D71/D761 | tested code; renamed repositories redirect within `api.github.com` | the registry rule: cross-origin hops are not needed here |
| D812 | Another GitHub (`GITHUB_SERVER_URL`) → action rows skipped | an Enterprise Server [uses its own repository](https://docs.github.com/en/enterprise-server@3.20/admin/managing-github-actions-for-your-enterprise/managing-access-to-actions-from-githubcom/enabling-automatic-access-to-githubcom-actions-using-github-connect) before one of the same name on github.com, so a lookup there can find another project | look up on github.com: could pin foreign code. Support it now: no known user |
| D813 | Action steps of a locked workflow are skipped; reusable workflows and images in it are pinned | an edit would break the workflow; the lockfile does not cover the other two | `ok`: would claim a check we do not make. Pin and tell the user to run `gh actions-lock`: broken until then |
| D814 | In an action file, a `uses:` whose text is a key under `dependencies:` is skipped too | a locked workflow may reach it through `$/` | ignore the lockfile there: can break a workflow. Skip all action files: loses pins that other repositories need |
| D815 | The lockfile is read only; unreadable or unknown shape → action rows `unresolved` | no edit without knowing whether it breaks something | ignore it |
| D816 | Moved versions use the existing rules and settings (D80–D82) | the owner decided them for Git tags | special defaults for GitHub |
| D817 | Extra warning: a floating, version-like comment moved and the old commit is at no tag | the attack on Trivy used commits that only looked official; the tag list is already there. Repositories that keep only floating tags get this warning once per move | silent: a foreign commit would be replaced without a word. Block: false alarms |
| D818 | A commit without a version comment stays `ok`, no request | existing rule D75; proof needs the whole history | ask GitHub for each commit: a fork's commit "resolves under the upstream `owner/repo` name" ([troubleshooting](https://github.com/github/gh-actions-lock/blob/main/docs/troubleshooting.md)), so the answer proves nothing |
| D819 | Error texts as in §8; private and missing look the same | GitHub answers both the same way | guess which one it is |
| D820 | Existing wait rule; no repeated requests while limited | GitHub warns that this can lead to a ban | wait until the reset time: up to an hour |
| D821 | Size cap, strict parser, own error texts (T8) | the answer comes from outside | pass server messages on |
| D822 | A new location type for GitHub repositories; `pin.own = ["github.com/my-org"]` works; nothing on github.com is "own" by itself | shared service, same as gitlab.com | derive it from the Git remote: a pull request job could shift trust |
| D823 | (M9c) updates use the existing version comparison; tags like `codeql-bundle-v2` are never bumped | one version rule | Renovate's prefix rules: later, if someone needs them |
| D824 | (M9c) age = `published_at` of the release; `pin.release-age-undated = commit-date` (D84) does not apply here | the server sets it | dates of commits or tags: the attacker writes them |
| D825 | (M9c) a tag moved after its release is a documented gap | nothing in the release list shows it | accept only releases marked `immutable`: even `actions/checkout` is not |
| D826 | The decision after the lookup (moved, update, age) moves from `pin-gitlab-ci/src/policy.rs` to pin-core and serves both plugins; GitLab output must not change | one place for security rules | a copy of about 150 lines |
| D827 | No new library and no `git` program; the small Git message format is parsed by our own code | constraints "light dependencies" and "no runtime tools" | `gix`: many crates. `git ls-remote`: uses the user's Git config and logins |
| D828 | Actions used inside other actions are not reported; the README names the lockfile for that | we cannot edit other people's files | list them: many requests without a possible fix |

## 13. Open questions that were answered

| Question | Answer | Proof |
|---|---|---|
| Does `v6` as an annotated tag give a commit or a tag object? | A commit, if `peel` is requested. `actions/checkout` `v6.0.3` is an annotated tag: object `9f698171…`, commit `df4cb1c0…` | live, 2026-12-25 |
| Tag or branch first? | Tag | [workflow syntax](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax) |
| Is the token of a workflow run enough? | Yes for public actions and its own repository. Its REST limit is 1,000 requests per hour per repository; a personal token has 5,000 | [rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) |
| What about renamed repositories? | The Git endpoint answers directly (`docker/docker`: 200). REST redirects within its host | live, 2026-12-25 |
| How do Enterprise Servers find actions? | On themselves; github.com only through GitHub Connect or a manual copy | [GHES docs](https://docs.github.com/en/enterprise-server@3.20/admin/managing-github-actions-for-your-enterprise/managing-access-to-actions-from-githubcom/about-using-actions-in-your-enterprise) |
| Do workflows allow YAML anchors? | Yes | [reusing configurations](https://docs.github.com/en/actions/reference/workflows-and-actions/reusing-workflow-configurations) |
| May `services:` entries be plain text? | Yes, GitHub's own schema allows text or a map | `actions/languageservices`, `workflow-v1.0.json` |

**Assumptions carried into the plan**

1. The runner accepts `docker://image:tag@sha256:…`. Its code (`actions/runner`, `PipelineTemplateConverter.cs`,
   `ActionManager.cs`) passes the text after `docker://` on unchanged. No workflow was run for this; M9a must do it once.
2. The plugin needs one small addition to the plugin interface: read one named repository file (the lockfile) before the
   scan. `ProjectFiles::get` already does this safely for GitLab. The plan chooses the form.

## 14. Changes to the main spec at close-out

§4: A1 output (D800), A1–A3 skip reasons, the lockfile rule. §6.1: crate and feature. §7.3: `GITHUB_TOKEN` rows (T3–T5).
§10: M9 split into three rows. §12: D790–D828. README: plugin section, token table, limits from §7, behaviour change note.

---

## Overview for the owner (plain language)

**Problem.** A workflow line like `uses: actions/checkout@v6` runs whatever the tag `v6` points to today. In March 2026
attackers moved 76 tags of a popular action to malware, and every workflow that named such a tag ran it.

**What it will do**, in three parts that ship one after the other:
1. **Images** in workflows (`docker://`, `container:`, `services:`) get a checksum, as in GitLab files today.
2. **Actions** and reusable workflows get the exact commit: `uses: actions/checkout@d23441a4…  # v6.1.0`
3. **`--update`** moves actions to newer versions, with the minimum-age guard.

**Safety**
- Public actions need no token. `GITHUB_TOKEN` is sent only if GitHub refuses the request without it, and only to GitHub's
  own addresses. No workflow file can change where it goes.
- If a version tag was moved after you pinned it, the run stops with an error instead of following it.

**What you will notice**
- It is on by default, like Helm. `--check` can turn red after the upgrade, because workflow files are now read.
- GitHub Enterprise Server is not supported. In a workflow run there, action lines are skipped with a reason. On your own
  computer the tool cannot recognise such a server, so you have to switch the action check off yourself.
- A commit without a version comment is accepted unchecked, as with GitLab today.

**Size.** About 1,700 lines of code plus 3,500 lines of tests (estimate). Part 2 is more than half of it.

**Two questions**

1. **Do we still build it?** In October GitHub released its own lockfile (`actions.lock`), which fixes the commits of actions
   without changing the workflow text. It does not cover images or reusable workflows.
   - *Default: yes, all three parts, images first.* In workflows that use GitHub's lockfile, pin-toolkit leaves the action
     lines alone, because changing them would break the workflow.
   - *Alternative: only part 1.* About a quarter of the work. For actions you would use GitHub's tool.
2. **Which version goes into the comment when the file says `@v6`?**
   - *Default: the exact one, `# v6.1.0`.* The commit then stays until you run `--update`, and a moved tag is an error.
   - *Alternative: `# v6`, as the spec says today.* It keeps your text, but every normal run then follows `v6` to its newest
     commit without a warning.
