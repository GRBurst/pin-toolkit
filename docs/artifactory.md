# Artifacts in Artifactory

This page explains how JFrog Artifactory stores images and charts, how we use it, and how the
components put an artifact reference together from their inputs. It is meant for anyone (or any agent)
who has to find the artifact behind a reference in a component or chart.

All names are examples:

| Example | Stands for |
|---|---|
| `registry.example.com` | The Artifactory host |
| `teama-docker-dev-local` … `teama-docker-prod-local` | One team's local Docker repositories, one per stage |
| `teama-oci-dev-local` … | The same team's local OCI repositories (charts) |
| `teamb-docker-dev-local`, `teamb-docker-virtual` | Another team's repositories |
| `company-docker-local` | A company-wide shared local repository |
| `central-dockerhub-remote`, `central-ghcr-remote` | Central proxies for Docker Hub and ghcr.io |
| `teama-docker-virtual` | Team A's virtual Docker repository |

## How Artifactory is built

### Repositories and their keys

Artifactory holds many repositories on one host. Each has a **key** (its name), a **package type**
and a **kind**. The key usually spells out all three: `<team>-<package type>-<stage>-<kind>`, for example
`teama-docker-dev-local`. Not every key follows this pattern (`company-docker-local`,
`central-dockerhub-remote`).

Package types we meet:

| Type | Holds | Addressed as |
|---|---|---|
| `docker` | Container images | `registry.example.com/<key>/<path>:<tag>` |
| `oci` | Any OCI artifact: Helm charts pushed with `helm push`, and images too | `oci://registry.example.com/<key>/<path>/<chart>:<version>` (charts), like Docker for images |
| `helm` | Classic Helm repositories (an `index.yaml`) | `https://registry.example.com/artifactory/api/helm/<key>` |
| `helmoci` | Helm charts in OCI form | like `oci` |

Our components use `docker` repositories for images and `oci` repositories for charts.

### Three kinds

**Local**: real storage, and the only kind you can push to. A team has one local per stage
(`teama-docker-dev-local`, `-int-local`, `-stage-local`, `-prod-local`), each with its own permissions
and retention. Shared company locals exist as well (`company-docker-local`, for example for CI tooling).

**Remote**: a caching proxy for an outside registry (`central-dockerhub-remote` → Docker Hub). The first
pull fetches from upstream and caches the result. A remote's tag list is upstream's tag list.

**Virtual**: a read-only view over an ordered list of other repositories, its **included
repositories**. It has no storage of its own. Example:

```
teama-docker-virtual
  included: teama-docker-dev-local, teama-docker-int-local, teama-docker-stage-local,
            company-docker-local, central-dockerhub-remote
  default deployment repository: none
```

A request to a virtual searches the included **locals first, then the remotes**, each group in the listed
order. The first match answers. As a result:

- One artifact can be reached under several references, and they all give the same digest:
  `company-docker-local/ci/kaniko:1.0`, `teama-docker-virtual/ci/kaniko:1.0`,
  `teamb-docker-virtual/ci/kaniko:1.0` (as long as both virtuals include `company-docker-local`).
- `teama-docker-virtual/alpine:3.21` doesn't mean that team A stores alpine. It is Docker Hub's alpine,
  fetched through the virtual's remote.
- A virtual only sees its own members. An image in `teama-docker-dev-local` is not found through
  `teamb-docker-virtual`.
- A virtual doesn't know about stages. If an image exists only in the dev local, it is still served
  through the virtual.
- Without a default deployment repository, a push to a virtual fails. Ours have none.

The kind and the member list are in `GET https://registry.example.com/artifactory/api/repositories/<key>`
(field `rclass`, and `repositories` for a virtual). The call needs credentials, and not every account
that can pull may also read it. The suffix of the key (`-local`, `-remote`, `-virtual`) is the
convention to fall back on.

### The Docker API path

Artifactory serves Docker and OCI through the "repository path" method: the first path segment after the
host is the repository key. The registry API calls are then:

```
reference:  registry.example.com/teama-docker-dev-local/myapp/api:1.4.0
manifest:   GET https://registry.example.com/v2/teama-docker-dev-local/myapp/api/manifests/1.4.0
tags:       GET https://registry.example.com/v2/teama-docker-dev-local/myapp/api/tags/list
```

Things that come up when reading through this API:

- **Docker Hub's `library/` namespace.** Docker Hub's official images (`alpine`, `nginx`, `docker`, …)
  are really `library/<name>`. Through a remote, or a virtual that includes one, Artifactory adds
  `library/` for manifest requests but not for tag lists: `…/teama-docker-virtual/alpine/manifests/3.21`
  answers 200, `…/teama-docker-virtual/alpine/tags/list` answers 404 `NAME_UNKNOWN`, and
  `…/teama-docker-virtual/library/alpine/tags/list` answers 200. Both spellings give the same digest.
  Paths with a namespace (`alpine/helm`) and images in a local are not affected.
- **Tag lists are paginated** (`?n=<count>&last=<tag>`, next page in the `Link: <…>; rel="next"` header).
  A remote or virtual passes on upstream's list, which can hold thousands of tags.
- **A virtual's tag list is the union of its members.** A tag in it may exist only in one member, for
  example only in the dev local or only upstream.
- **Missing and forbidden look alike.** A local or remote answers 404 for a missing tag. A virtual can
  answer 403 for a tag that is gone. A 401/403 can therefore mean "no permission" or "not there".
- **Multi-arch digests.** Without an `Accept` header for the OCI image index or Docker manifest list, the
  answer may be one platform's manifest instead of the index. The digest to pin is the index's.
- **Permissions are per repository, credentials per host.** One account can read
  `teama-docker-virtual` and get 403 on `teamb-docker-dev-local` or `company-docker-local`. Our CI
  account, the cluster's pull secret and a person's account can have different rights.

## How we use it

- **Pushes go to our own locals, one per stage.** Mirrors, builds and charts land in
  `teama-docker-dev-local` / `teama-oci-dev-local`. Promotion copies a tag from one stage's local into
  the next one's (see [promotion](promotion.md)). The source stays where it was.
- **A stage's values point at that stage's local.** Values for dev name `teama-docker-dev-local/…`, values
  for a later stage name `teama-docker-int-local/…` or `-stage-local/…`. The stage then runs only what
  was promoted into it, and a missing promotion fails the pull instead of silently coming from dev. The
  cluster also enforces this: an admission policy refuses pods whose image comes from a `*-virtual`
  repository (noted in our values files). Repository stage names don't have to match cluster stage
  names. For example, a cluster stage called "test" can use the `int` local.
- **Virtuals for everything that is pulled, not deployed**: CI job images, service containers in tests,
  base images, local experiments. One URL reaches our locals, the shared company locals and Docker Hub.
  Pin these by digest, since a tag behind a remote can move.
- **Our own repositories first.** References to another team's virtual or local (`teamb-docker-virtual/…`)
  still exist from the time our own virtual had no Docker Hub remote. They work only as long as that
  team grants us read access. The same path through our own virtual gives the same digest, unless the
  image is in one of their locals. Images our virtual can't reach (no remote for that upstream registry)
  are copied into our own local with [`mirror-image`](mirroring.md).
- **Not every reference is Artifactory.** Mirror sources point at public registries (`ghcr.io/…`,
  `docker.io/…`, a bare `alpine:3.21` means `docker.io/library/alpine:3.21`), and `kaniko-build`
  defaults to the GitLab project registry (`$CI_REGISTRY_IMAGE`). There the first path segment is a
  namespace, not a repository key.

## Where references appear and how they are put together

A reference is not always one string. Depending on where it is, it is one value, a variable, or
parts spread over several inputs or values that a component or script joins. Different components split
the same parts differently, and images and charts are split in different ways. The shapes below all
occur in our CI files, components, values files and tests.

### One string

The whole reference (`host/key/path:tag`, optionally `@sha256:…`) is in one value:

```yaml
job:
  image: registry.example.com/teama-docker-virtual/docker:27-cli      # string
  services:
    - registry.example.com/company-docker-local/kubedock:latest       # string
    - name: registry.example.com/teama-docker-virtual/nginx:1.27-alpine # map: name is the reference,
      alias: web                                                      # alias/entrypoint/command are not
other-job:
  image:
    name: registry.example.com/teama-docker-dev-local/ci/tools:1.0.0@sha256:…
    entrypoint: [""]
```

The same shape appears in component inputs that take a job image (`image`, `helm_image`,
`builder_image`, `workspace_builder_image`; their defaults are in the template's `spec.inputs`), in
`kaniko-build`'s `destination` and `cache_repo`, in a chart value that is a single string
(`image: registry.example.com/teama-docker-dev-local/myapp:1.4.0`), and in pin files such as
`images/mirrors/<name>/source` (`upstream.example.org/vendor/tool:v1.2@sha256:…`).

### Behind a variable

The value is `$NAME`, and the reference is in a `variables:` block (top level, the job, an
`extends:`ed job, or the project's CI/CD settings):

```yaml
variables:
  TOOLS_IMAGE: registry.example.com/teama-docker-dev-local/ci/tools:1.2.0
  APP_VERSION: "1.0.0-rc$CI_PIPELINE_IID-$CI_COMMIT_SHORT_SHA"   # built from predefined variables
job:
  image: $TOOLS_IMAGE
```

A variable can itself contain variables. Predefined ones (`$CI_COMMIT_TAG`, `$CI_PIPELINE_IID`,
`$CI_REGISTRY_IMAGE`, …) are only known when the pipeline runs. A reference that depends on one can't be
resolved from the files alone. Inside a component, `$[[ inputs.x ]]` is replaced with the input value
(or its default) when the component is included.

Scripts also build references at runtime. Example from `ci/image.yml`: the variable holds a reference
without the right tag, the tag comes from a file, and the script joins them as `${IMAGE%:*}:$TAG`. The
file is `<dir>/VERSION` for a built image, or the tag part of the pin in `<dir>/source` for a mirror.

### Image parts in separate inputs

| Component | Inputs | Joined as | Notes |
|---|---|---|---|
| `mirror-image` (source) | `source_registry`, `source_image`, `source_tag`, `source_digest` | `<source_registry>/<source_image>:<source_tag>`, or `@<source_digest>` | Where the split falls is up to the caller. A public source: `source_registry: ghcr.io/someorg` + `source_image: tool`. An Artifactory source: `source_registry: registry.example.com` + `source_image: teama-docker-virtual/alpine`. In that case the **repository key is in `source_image`**. |
| `mirror-image` (target) | `target_registry` [Artifactory host], `target_repo`, `target_image` [= `source_image`], `target_tag` [`<source_tag>-$CI_COMMIT_TAG`] | `<target_registry>/<target_repo>/<target_image>:<target_tag>` | `target_registry` is the host only. `target_repo` is the key plus an optional path (`teama-docker-dev-local/myapp`). The key must be a local. |
| `image-promote` | `registry`, `source_repo`, `target_repo`, `image_name`, `tag` | `<registry>/<source_repo>/<image_name>:<tag>` → `<registry>/<target_repo>/<image_name>:<tag>` | `source_repo`/`target_repo` are **bare keys**. The path is in `image_name` (`myapp/api`). Uses the promote API `https://<registry>/artifactory/api/docker/<source_repo>/v2/promote`, with `crane copy` as fallback. |

The same image can therefore be written as `teama-docker-dev-local/myapp` + `tool` in `mirror-image`
and as `teama-docker-dev-local` + `myapp/tool` in `image-promote`.

### Image parts in chart values

```yaml
image:                                   # host, key and path in one value
  repository: registry.example.com/teama-docker-dev-local/myapp/api
  tag: "%MYAPP_VERSION%"
redis:
  image:                                 # host separate; repository starts with the key
    registry: registry.example.com
    repository: teama-docker-dev-local/myapp/redis
    tag: "7.2-rc1"
```

- Which keys a chart uses (`repository`/`tag`, `registry`/`repository`/`tag`, a single `image:` string, a
  `digest` field) is defined by each chart's templates, not by us.
- The tag is often a placeholder. `helm-build-push` replaces the literal `image_tag_placeholder` with
  `image_tag_value` when packaging, even inside a full string (`…/myapp:%MYAPP_VERSION%`). The value has
  to equal the `target_tag` the image was mirrored to, usually `<upstream version>-$CI_COMMIT_TAG`, so the
  real tag is known only in the CI file.
- Base values and stage values are merged. A later stage usually overrides only the repository (another
  stage's local) and keeps the same path and tag.
- `chart-promote-check` renders both stages' charts and compares, per container, the digests the images
  resolve to. The key may differ between stages; the digest must be the same.

### Chart references: OCI and classic Helm repositories

Charts come in two kinds, and the scheme of `upstream_chart_repo` decides how the parts are joined:

| Scheme | `upstream_chart_repo` | Pulled as | `upstream_chart_name` |
|---|---|---|---|
| `oci://` | The full chart reference without version: `oci://registry.example.com/teama-oci-dev-local/myapp/charts/mychart` | `helm pull <upstream_chart_repo> --version <upstream_chart_version>` | Repeats the last segment. Not used to pull; it names the unpacked directory and the mirrored chart, so it must match the chart |
| `https://` | The URL of a classic repository index: `https://charts.example.org/team`, for Artifactory `https://registry.example.com/artifactory/api/helm/<key>` | `helm pull <upstream_chart_name> --repo <upstream_chart_repo> --version …` | The chart in that index |

`upstream_chart_username`/`upstream_chart_password` are used for `helm registry login` on the OCI host,
or as `--username`/`--password` for a classic repository. With Artifactory as the upstream they are the
Artifactory credentials (`$ARTIFACTORY_USER`, `$ARTIFACTORY_ACCESSTOKEN`).

On the push side the chart name is **not** part of the repository input. Each component adds it:

| Component | Inputs | Pushed to |
|---|---|---|
| `helm-build-push` | `oci_registry` [host], `oci_repo`, `chart_name`, `chart_version` [`$CI_COMMIT_TAG`] | `oci://<oci_registry>/<oci_repo>/<chart_name>:<chart_version>` |
| `helm-build-push-repo-chart` | the same, `chart_name` optional (else `Chart.yaml`'s name) | the same |
| `mirror-chart` | `target_registry` [host], `target_repo`, `target_namespace`, plus the upstream inputs | `oci://<target_registry>/<target_repo>/<namespace>/<upstream_chart_name>:<upstream_chart_version>`. `<namespace>` is `target_namespace`, or derived from the upstream URL: without scheme, and for OCI without the last segment. `oci://upstream.example.org/org/mychart` → `upstream.example.org/org`, `https://charts.example.org/team` → `charts.example.org/team` |
| `chart-promote-check` (reads) | `from_chart_repo`, `to_chart_repo`, `chart_name`, `version` [`$CI_COMMIT_TAG`] | Reads `oci://<repo>/<chart_name>:<version>`. The repo inputs **include the host but no scheme** (`registry.example.com/teama-oci-dev-local/myapp/charts`), and the job logs in to the first segment |

So one chart in `teama-oci-dev-local` can be written three ways: `oci_repo: teama-oci-dev-local/myapp/charts`
+ `chart_name: mychart` when pushing, `upstream_chart_repo: oci://registry.example.com/teama-oci-dev-local/myapp/charts/mychart`
when pulling, and `from_chart_repo: registry.example.com/teama-oci-dev-local/myapp/charts` in the check.

### Chains: one component's output is another's input

Pipelines chain components, usually through a variable that holds the joined result of an earlier job:

```yaml
variables:
  UPSTREAM_CHART: oci://upstream.example.org/org/mychart
  # what mirror-chart below pushes: target_repo + derived namespace + chart name
  MIRRORED_CHART: oci://registry.example.com/teama-oci-dev-local/myapp/charts/upstream/upstream.example.org/org/mychart

include:
  - component: …/mirror-chart@x.y.z
    inputs:
      upstream_chart_repo: $UPSTREAM_CHART
      upstream_chart_name: mychart
      upstream_chart_version: "1.2.3"
      target_repo: teama-oci-dev-local/myapp/charts/upstream
  - component: …/helm-build-push@x.y.z
    inputs:
      upstream_chart_repo: $MIRRORED_CHART        # pulls the mirror, not upstream
      upstream_chart_name: mychart
      upstream_chart_version: "1.2.3"
      chart_name: myapp
      oci_repo: teama-oci-dev-local/myapp/charts
      image_tag_placeholder: "%MYAPP_VERSION%"
      image_tag_value: "v2.0.0-$CI_COMMIT_TAG"   # = mirror-image's target_tag
```

Links that recur:

- `mirror-chart`'s target (`target_repo` + namespace + chart) = `helm-build-push`'s `upstream_chart_repo`.
- `helm-build-push(-repo-chart)`'s `oci_repo` + chart name = the `oci://…` that `helm-validate`,
  `helm-build-push` or `mirror-chart` pull next (our integration tests do this with one `oci://` variable).
- Host + `oci_repo` of the tested stage = `chart-promote-check`'s `from_chart_repo`.
- `mirror-image`'s `target_tag` = `helm-build-push`'s `image_tag_value` = `image-promote`'s `tag`.
- `mirror-image`'s `target_repo` + `target_image` = the repository in the chart values, plus the host.

To resolve the artifact behind an input, follow the chain back to the job that writes it and join that
job's inputs the way that component does.

## Taking a reference apart

To find the artifact behind a reference:

1. **Host.** The first segment up to `/`. If it is the Artifactory host, the next segment is a repository
   key. Anything else (`ghcr.io`, `docker.io`, the GitLab registry) is an ordinary registry whose path is
   namespace plus image. No host at all means Docker Hub.
2. **Repository key and kind.** The second segment, kind from the API or the key's suffix. A local
   holds the artifact itself. A remote proxies one upstream. A virtual can answer from any member, in
   the order above.
3. **Path, tag, digest.** The rest up to `:` is the image path. After `:` comes the tag, after `@` the
   digest. When both are given, the digest decides and the tag is only a label.
4. **Reassemble first.** Find the shape (one string, a variable, split inputs, chart values, an
   `oci://` or `https://` chart repository; see
   [where references appear](#where-references-appear-and-how-they-are-put-together)). Join the parts the
   way that component does, and follow a chain back to the job that writes the artifact. Variables that
   depend on the pipeline (`$CI_COMMIT_TAG`, `$CI_PIPELINE_IID`) and `%…%` placeholders are known only at
   runtime. Without them, only part of the reference is known.
5. **What a lookup needs:** credentials for the host, read permission on that exact repository (and, for
   a virtual, on the member that holds the artifact), the full path (for official Docker Hub images
   behind a remote or virtual, `library/<name>` in tag lists), and the tag or digest.
6. **Compare by digest, not by string.** References with different keys (local vs. virtual, our virtual
   vs. another team's) can point at the same artifact. The same tag in two stage locals can be two
   different artifacts.
