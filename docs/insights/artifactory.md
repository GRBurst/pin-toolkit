# How Artifactory serves Docker, OCI and Helm

JFrog Artifactory can act as a container registry and as a Helm chart store. Resolving or pinning a
reference that points at Artifactory therefore needs a few facts that a plain registry does not have:
the first path segment is a repository key, a repository has a kind, and what a lookup returns depends
on that kind and on the caller's permissions.

This page collects those facts. Claims taken from the vendor or standards documentation carry a
reference number (see [References](#references)); statements marked **observed** come from
experimenting with a live instance and are not documented behaviour, so they may differ between
versions and configurations.

All names are examples:

| Example | Stands for |
|---|---|
| `registry.example.com` | The Artifactory host |
| `team-a-docker-dev-local`, `team-a-docker-prod-local` | A team's local Docker repositories, one per stage |
| `team-a-oci-dev-local` | A local OCI repository, used for Helm charts |
| `team-a-docker-virtual` | A virtual Docker repository |
| `docker-hub-remote` | A remote repository that proxies Docker Hub |
| `other-team-docker-dev-local` | A repository of another team |

## Repositories, keys and kinds

Artifactory holds many repositories on one host. Each has a **key** (its name), a **package type** and
a **kind** (`rclass`). Many installations encode all three in the key
(`<team>-<package type>-<stage>-<kind>`, for example `team-a-docker-dev-local`), but that is only a
convention: Artifactory does not require it.

### Package types

The repository configuration lists, among others, the package types `docker`, `oci`, `helm` and `helmoci`
[4]. The ones relevant to images and charts:

| Type | Holds | Addressed as |
|---|---|---|
| `docker` | Container images | `registry.example.com/<key>/<path>:<tag>` (repository path method) |
| `oci` | OCI artifacts [3] | `registry.example.com/<key>/<path>:<tag>`; Helm charts as `oci://registry.example.com/<key>/<path>/<chart>:<version>` |
| `helmoci` | Helm charts stored as OCI artifacts [5] | `oci://registry.example.com/<key>/<path>/<chart>:<version>` |
| `helm` | Classic Helm repository with an `index.yaml` [5] | `https://registry.example.com/artifactory/api/helm/<key>` |

`helm push` to an `oci://` reference works against the OCI-based types; the classic `helm` type is
used with `helm repo add` or `helm pull --repo` [5][6][7].

### Three kinds

**Local** repositories store the artifacts an organisation uploads or builds itself [1]. They are the repositories you push to.

**Remote** repositories are caching proxies for an outside registry (for example Docker Hub) [1].

**Virtual** repositories aggregate local, remote and other virtual repositories of the same package type
behind one URL. They store nothing themselves [8]. In the configuration JSON a virtual lists its
members in `repositories` and may name a `defaultDeploymentRepo` [4]:

```
team-a-docker-virtual
  repositories: team-a-docker-dev-local, team-a-docker-prod-local, docker-hub-remote
  defaultDeploymentRepo: (none)
```

The kind and the member list are in `GET https://registry.example.com/artifactory/api/repositories/<key>`
[4]. The call needs credentials, and an account that can pull may not be allowed to read it. The key
suffix (`-local`, `-remote`, `-virtual`) is the convention to fall back on.

### How a virtual repository resolves a request

- The search order is always: local repositories, then remote repository caches, then the remote
  repositories themselves. Within each group, the order is the order in the virtual's member list [8].
- Include and exclude patterns on a member can filter it out for a given artifact path [8].
- If a member has **Priority Resolution** set, metadata is merged only from the prioritised
  repositories first; for Docker repositories this needs the system property
  `resolveDockerTagsByTimestamp` [9][10]. A virtual with **Resolve Docker Tags By Latest Timestamp** enabled returns the
  image most recently deployed to one of its members instead of the first match in the resolution
  order [2].
- Deploying to a virtual repository goes to its **Default Deployment Repository** [4][8]. A virtual
  without one has no push target.

Consequences for references:

- One artifact can be reached under several references, and they have the same digest: the local
  `team-a-docker-dev-local/ci/tool:1.0` and the virtual `team-a-docker-virtual/ci/tool:1.0`, if the virtual
  includes that local.
- `team-a-docker-virtual/alpine:3.21` does not mean the team stores `alpine`. If no local has it, it is
  Docker Hub's image, fetched and cached through the remote.
- A virtual only sees its own members. An image in `team-a-docker-dev-local` is not found through another
  team's virtual unless that virtual includes it.
- A virtual does not know about promotion stages. An image that exists only in a dev local is served by
  the virtual too.
- A tag behind a remote can move upstream, so pin it by digest.

## The registry API path

For Docker and OCI, Artifactory supports three ways of mapping a client address to a repository:
**repository path** (`<host>/<repo key>/<image>`), **subdomain** (`<repo key>.<host>/<image>`) and
**port** [2]. With the repository path method, the first path segment after the host is the
repository key. For SaaS instances, the documented formats include `<instance>.jfrog.io/<key>` and
`<instance>-<key>.jfrog.io` [2]. The rest of this page assumes the repository path method.

Registry API calls then use the standard Distribution API [11] with the key as the first part of the name:

```
reference:  registry.example.com/team-a-docker-dev-local/myapp/api:1.4.0
manifest:   GET https://registry.example.com/v2/team-a-docker-dev-local/myapp/api/manifests/1.4.0
tags:       GET https://registry.example.com/v2/team-a-docker-dev-local/myapp/api/tags/list
```

Any other host (`ghcr.io`, `docker.io`, a GitLab registry) is an ordinary registry whose first path
segment is a namespace, not a repository key.

### Things that come up when reading through this API

- **Docker Hub's `library/` namespace.** Docker Hub's official images (`alpine`, `nginx`, …) live under
  `library/<name>` upstream. **Observed**, through a remote or a virtual that includes one: a manifest
  request for `…/team-a-docker-virtual/alpine/manifests/3.21` answers 200, while
  `…/team-a-docker-virtual/alpine/tags/list` answers 404 `NAME_UNKNOWN` and
  `…/team-a-docker-virtual/library/alpine/tags/list` answers 200. Multi-segment names (`alpine/helm`) and
  images in a local are not affected. This is not described in the vendor documentation; test your
  instance.
- **Tag lists are paginated.** The Distribution spec defines `?n=<count>&last=<tag>` and a `Link` header
  with `rel="next"`, and recommends clients prefer the header [11].
- **A virtual's tag list is a union of its members** (**observed**). A tag in it may exist in only one
  member, for example only in a dev local or only upstream.
- **Missing and forbidden can look alike** (**observed**). A local or remote answers 404 for a missing
  tag, but a virtual may answer 403 for a tag that is gone. The Distribution spec only defines 404 for a
  missing manifest [11]; how an instance reports unauthorised or missing resources depends on its
  configuration, so a 401/403 can mean "no permission" or "not there".
- **Multi-arch digests.** A client should send an `Accept` header naming the manifest types it supports
  [11]. For a multi-platform image, the digest to pin is the one of the image index (OCI) or manifest list
  (Docker), so the header must list it:

  ```
  Accept: application/vnd.oci.image.index.v1+json,
          application/vnd.docker.distribution.manifest.list.v2+json,
          application/vnd.oci.image.manifest.v1+json,
          application/vnd.docker.distribution.manifest.v2+json
  ```

  The digest is returned in the `Docker-Content-Digest` response header of a `HEAD` or `GET`. The spec
  notes that older registries may not send it [11], so fall back to hashing the manifest body.
- **Permissions are per repository, credentials per host.** One account can read
  `team-a-docker-virtual` and get 403 on `other-team-docker-dev-local`. A CI account, a cluster's pull
  secret and a person's account can all have different rights. For a virtual, the caller also needs
  rights on the member that holds the artifact.

### Promotion

Artifactory documents a promotion endpoint for Docker repositories that copies or moves an image
(`POST /artifactory/api/docker/<source repo key>/v2/promote`, body with `targetRepo`, `dockerRepository`,
and optional `tag`, `targetTag`, `copy`) [2]. The source and target are repository keys, and the image
path is a separate field. Whether the same endpoint is available for `oci` or `helmoci` repositories is
not stated in the pages consulted. A generic registry client (for example copying with a tool that speaks
the Distribution API) works on any registry and is the fallback.

## What this means for resolving and pinning

1. **Find the host first.** If it is an Artifactory host, the next segment is a repository key. For any
   other host, the path is namespace plus image. A reference without a host means Docker Hub
   (`alpine:3.21` is `docker.io/library/alpine:3.21`; see the examples in [12]).
2. **Know the kind of the key.** A local holds the artifact, a remote proxies one upstream, a virtual
   may answer from any member in the order above. If the repository API is not readable, use the key
   suffix as a hint and mark it as a guess.
3. **Digest wins over tag.** The pull syntax is `NAME[:TAG|@DIGEST]` [12]. For a reference that carries
   both (`name:tag@sha256:…`), common clients resolve by the digest and treat the tag as a label
   (**observed**, not stated on that page).
4. **A lookup needs** credentials for that host, read permission on the exact repository, the full
   path (including `library/` for official Docker Hub images in tag lists), and the tag or digest.
5. **Compare by digest, not by string.** Different keys (local versus virtual, one team's virtual
   versus another's) can point at the same artifact, and the same tag in two stage locals can be two
   different artifacts.
6. **Pin through the same address the consumer uses.** A digest is the same behind a local and a virtual
   that includes it, but a pull secret may only be valid for one of them.
7. **Do not treat a 403 as "does not exist".** Report it as "not accessible or not found".

## References

1. JFrog, Local Repositories — https://docs.jfrog.com/artifactory/docs/local-repositories
2. JFrog, Additional Docker Information (access methods, promote, resolve Docker tags by timestamp) — https://docs.jfrog.com/artifactory/docs/additional-docker-information
3. JFrog, OCI Repositories — https://docs.jfrog.com/artifactory/docs/oci-repositories
4. JFrog, Configuration JSON files (`rclass`, `packageType`, `repositories`, `defaultDeploymentRepo`) — https://docs.jfrog.com/integrations/docs/configuration-json-files
5. JFrog, Kubernetes Helm Chart Repositories (Helm OCI, classic `api/helm/<key>`) — https://docs.jfrog.com/artifactory/docs/kubernetes-helm-chart-repositories
6. Helm, Use OCI-based registries — https://helm.sh/docs/topics/registries/
7. Helm, `helm pull` (`--repo`, `--version`) — https://helm.sh/docs/helm/helm_pull/
8. JFrog, Virtual Repositories (resolution order, include/exclude patterns, default deployment repository) — https://docs.jfrog.com/artifactory/docs/virtual-repositories
9. JFrog, Remote Repositories (Priority Resolution) — https://docs.jfrog.com/artifactory/docs/remote-repositories
10. JFrog, Local Repositories (Priority Resolution for Docker needs `resolveDockerTagsByTimestamp`) — https://docs.jfrog.com/artifactory/docs/local-repositories
11. OCI Distribution Specification (manifests, `Accept`, `Docker-Content-Digest`, tag pagination) — https://specs.opencontainers.org/distribution-spec/
12. Docker, `docker image pull` (reference syntax) — https://docs.docker.com/reference/cli/docker/image/pull/
