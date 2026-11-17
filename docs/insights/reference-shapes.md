# Shapes of image and chart references in CI and Helm

A container image or Helm chart is one artifact, but its reference is not always one string. Depending
on where it appears it may be a single value, a variable, several inputs of a CI component, or several
values in a Helm values file. Different components cut the same reference at different points, and
charts and images are cut differently. A tool that pins or resolves references has to reassemble the
parts before it can look anything up.

This page lists the shapes, with generic examples. For how Artifactory interprets the parts, see
[artifactory.md](artifactory.md); for how GitLab expands variables in these places, see
[gitlab-variables.md](gitlab-variables.md). Claims with a number refer to the
[References](#references).

Example names: `registry.example.com` (an Artifactory host), `team-a-docker-dev-local` and
`team-a-oci-dev-local` (local repositories), `team-a-docker-virtual` (a virtual repository),
`upstream.example.org` and `charts.example.org` (public upstreams).

## The coordinate model

Every reference can be read as up to seven parts:

| Part | Example | Notes |
|---|---|---|
| scheme | `""`, `oci://`, `https://` | Empty for container images, `oci://` for Helm charts in OCI registries, `https://` for classic Helm repositories [6][7] |
| host | `registry.example.com`, `localhost:5000` | `host[:port]`. If the first segment has no `.` or `:` and is not `localhost`, Docker clients treat it as part of the path and use `docker.io` [1] |
| repository key | `team-a-docker-dev-local` | Only when the host is an Artifactory registry addressed by repository path; empty for other registries (see [artifactory.md](artifactory.md)) |
| path | `myapp`, `myapp/charts` | Zero or more path components inside the repository (or the namespace, on other registries) |
| name | `api`, `mychart` | The last path component before `:` or `@` |
| tag | `1.4.0` | `[a-zA-Z0-9_][a-zA-Z0-9._-]{0,127}` [2]; for charts the chart version |
| digest | `sha256:<64 hex>` | `sha256:` followed by 64 lowercase hex characters [3] |

Serialised forms:

```
image:                 host/[key/][path/]name[:tag][@digest]
OCI chart:             oci://host/[key/][path/]name[:version]
classic Helm repo:     https://host/artifactory/api/helm/<key>       (chart name and version are separate)
```

The reference grammar (`name [":" tag] ["@" digest]`, with the optional domain before the first `/`) is
defined by the `distribution/reference` package [1]. The repository-name pattern for the registry API is
in the Distribution spec [2]. When both tag and digest are present, clients resolve by digest (see
[artifactory.md](artifactory.md)).

Two observations drive everything below:

- **Joining is associative.** `key + "/" + path + "/" + name` is the same string wherever the cuts
  fall. `team-a-docker-dev-local/myapp` + `tool` and `team-a-docker-dev-local` + `myapp/tool` name the
  same image. Whether a component expects the key alone, or the key plus a path, is a property of that
  component, not of the reference.
- **Cuts are ambiguous on their own.** Given inputs `repo` and `name`, the text `a/b` + `c` could be
  key `a`, path `b`, name `c`, or key `a/b`, name `c`. Only a list of the host's repository keys, or
  knowledge of the component, settles it.

## Shape 1: one string

The whole reference is a single value.

```yaml
job:
  image: registry.example.com/team-a-docker-virtual/docker:27-cli          # string
  services:
    - registry.example.com/team-a-docker-dev-local/helper:1.0               # string
    - name: registry.example.com/team-a-docker-virtual/nginx:1.27-alpine    # map form: only `name` is the reference
      alias: web
other-job:
  image:
    name: registry.example.com/team-a-docker-dev-local/ci/tools:1.0.0@sha256:…
    entrypoint: [""]
```

`image` and `services` accept a string or a map whose `name` is the reference; `alias` and `entrypoint`
are not references [4][5]. The same shape appears in component inputs that take a job image, in a
build component's `destination`, in a chart value that is one string (`image: registry.example.com/…`),
and in pin files that list one upstream reference per file.

## Shape 2: behind a variable

```yaml
variables:
  TOOLS_IMAGE: registry.example.com/team-a-docker-dev-local/ci/tools:1.2.0
job:
  image: $TOOLS_IMAGE
```

The reference lives in a `variables:` entry (top level, job, a hidden job that is extended, or project
settings). A variable can contain other variables. Predefined variables such as `$CI_COMMIT_TAG` or
`$CI_PIPELINE_IID` exist only when the pipeline runs, so a reference that contains one cannot be resolved
from the files alone. Details on where each variable comes from are in
[gitlab-variables.md](gitlab-variables.md).

Scripts also build references at run time, for example by taking a variable that holds a reference
without the final tag and appending a tag read from a file: `${IMAGE%:*}:$TAG`. That is shell parameter
expansion at job run time and invisible to a static reader of the YAML.

## Shape 3: image parts in separate inputs

A component, template or script takes the parts as separate inputs and joins them. The same image is cut
in different places by different components. Generic examples:

| Component kind | Inputs | Joined as | Note |
|---|---|---|---|
| Mirror, source side | `source_registry`, `source_image`, `source_tag` (or digest) | `<source_registry>/<source_image>:<source_tag>` | The caller decides where the cut falls: `ghcr.io/someorg` + `tool`, or an Artifactory host + `team-a-docker-virtual/alpine`, where the **repository key is inside the image input** |
| Mirror, target side | `target_registry` (host only), `target_repo`, `target_image`, `target_tag` | `<target_registry>/<target_repo>/<target_image>:<target_tag>` | `target_repo` is the key plus an optional path (`team-a-docker-dev-local/myapp`); the key must name a local repository |
| Promote | `registry`, `source_repo`, `target_repo`, `image_name`, `tag` | `<registry>/<source_repo>/<image_name>:<tag>` and the same with `target_repo` | The repo inputs are **bare keys**; the path is part of `image_name` (`myapp/api`) |

So one image is `team-a-docker-dev-local/myapp` + `tool` for a mirror component and
`team-a-docker-dev-local` + `myapp/tool` for a promote component.

## Shape 4: image parts in chart values

A chart's templates, not the CI system, define how its values spell an image. Common forms:

```yaml
image:                                     # host, key and path in one value
  repository: registry.example.com/team-a-docker-dev-local/myapp/api
  tag: "1.4.0"
redis:
  image:                                   # host separate; repository starts with the key
    registry: registry.example.com
    repository: team-a-docker-dev-local/myapp/redis
    tag: "7.2"
```

Other charts use a single `image: host/path:tag` string, add a `digest` field, or default the tag to the
chart's `appVersion`. To know which, read the chart's templates.

How the tag gets into the values varies:

- a literal tag in the values file;
- a **placeholder** (for example `%APP_VERSION%`) that a pipeline replaces when it packages the chart,
  possibly inside a longer string — a convention of some pipelines, not of Helm;
- a tag the templates compute from other values, such as a version plus the chart version;
- the chart version itself used as the image tag.

Base values and per-environment values are usually combined by the deployment tooling, so an
environment file often overrides only the repository and keeps path and tag. Which keys are overridden
is a property of that tooling.

## Shape 5: chart references

Helm has two kinds of chart repository, and the scheme decides how the parts fit together:

| Kind | Reference | Pulled with | Name and version |
|---|---|---|---|
| OCI registry | `oci://registry.example.com/team-a-oci-dev-local/myapp/charts/mychart` | `helm pull <ref> --version <v>` [6] | The chart name is the **last path segment of the reference**; the version is separate (`--version`), or the reference ends in `@sha256:…` [6] |
| Classic repository | `https://charts.example.org/team` (an `index.yaml` repository) | `helm pull <chart> --repo <url> --version <v>` [7] | The chart name is a **separate argument**; the URL does not contain it |

Where a chart appears in other places the shape changes again:

- **`helm push`** takes `oci://host/key/path` with **no chart name and no tag**; both are taken from the
  chart archive's `Chart.yaml` (`name`, `version`) [6]. A push component's repository input therefore
  excludes the name, while a pull component's input for the same chart includes it.
- **`Chart.yaml` dependencies** use `repository: oci://host/key/path` **without the chart name** and a
  separate `name` and `version` [6].
- A **mirror** component for charts typically needs source scheme, repository, name and version, and a
  target host, repository and optional namespace. Some derive a namespace from the upstream URL (scheme
  removed, and for OCI the last segment removed) so that mirrored charts from different upstreams do not
  collide. A reader of the pipeline has to know that rule to compute where the mirror landed.
- A **comparison/check** component may take repositories as `host/key/path` **without a scheme** and add
  `oci://` itself, and may log in to the first segment.

So one chart can be written three ways:

```
push:   repo: team-a-oci-dev-local/myapp/charts            name: mychart      (host separate, no scheme)
pull:   oci://registry.example.com/team-a-oci-dev-local/myapp/charts/mychart
check:  registry.example.com/team-a-oci-dev-local/myapp/charts                 (no scheme, no name)
```

## Shape 6: chains

Pipelines chain components, usually through a variable that holds the joined result of an earlier job,
and some values must agree across components. A generic example:

```yaml
variables:
  UPSTREAM_CHART: oci://upstream.example.org/org/mychart
  # what the mirror job below writes: target repo + derived namespace + chart name
  MIRRORED_CHART: oci://registry.example.com/team-a-oci-dev-local/myapp/charts/upstream/upstream.example.org/org/mychart

include:
  - component: <a chart mirror component>
    inputs:
      upstream_chart_repo: $UPSTREAM_CHART
      upstream_chart_version: "1.2.3"
      target_repo: team-a-oci-dev-local/myapp/charts/upstream
  - component: <a chart build component>
    inputs:
      upstream_chart_repo: $MIRRORED_CHART      # pulls the mirror, not upstream
      oci_repo: team-a-oci-dev-local/myapp/charts
      image_tag_placeholder: "%APP_VERSION%"
      image_tag_value: "v2.0.0-$CI_COMMIT_TAG"  # must equal the tag the image mirror job writes
```

Links that recur:

- a mirror's target (repository + namespace + name) = the next job's source;
- the repository and name a build job pushes to = the `oci://…` reference another job pulls;
- the tag an image mirror job writes = the tag substituted into the chart values = the tag a promote job
  copies;
- the repository a mirror job writes + image name = the repository named in the chart values.

These links hold only by convention: nothing in YAML ties them, so a hand-maintained variable can drift
from what the producing job writes (a typical failure: the consumer keeps reading an old path after the
producer's target changed). To resolve an input, follow the chain back to the job that writes the
artifact and join that job's inputs the way its component does.

## Taking a reference apart

1. **Reassemble.** Identify the shape, join the parts the way their component does, and follow chains
   to the producing job. Variables that depend on the pipeline and placeholders such as `%APP_VERSION%`
   are known only at run time.
2. **Split.** Strip a leading `oci://` or `https://`; split the host at the first `/` (apply the
   Docker host rule above); split `@digest` from the right, then `:tag` (only after the host, so a port
   such as `:8443` is not read as a tag) [1].
3. **Interpret.** If the host is an Artifactory host addressed by repository path, the first path
   segment is a repository key; otherwise it is a namespace.
4. **Compare by digest**, not by string (see [artifactory.md](artifactory.md)).

## References

1. `distribution/reference`: grammar and Docker Hub normalisation — https://github.com/distribution/reference/blob/main/reference.go and https://github.com/distribution/reference/blob/main/normalize.go
2. OCI Distribution Specification (repository-name and tag patterns) — https://specs.opencontainers.org/distribution-spec/
3. OCI Image Specification, descriptor digests — https://github.com/opencontainers/image-spec/blob/main/descriptor.md
4. GitLab CI/CD YAML reference (`image`, `services`) — https://docs.gitlab.com/ci/yaml/
5. GitLab, services — https://docs.gitlab.com/ci/services/
6. Helm, Use OCI-based registries (`helm push`, `helm pull oci://`, chart dependencies) — https://helm.sh/docs/topics/registries/
7. Helm, `helm pull` (`--repo`) — https://helm.sh/docs/helm/helm_pull/
