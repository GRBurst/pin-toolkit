//! Shared harness of the pin-helm integration tests (§F.10): a fake
//! registry on wiremock, a `Ctx` over it and `plan` through `DynPlugin`.
//! Registry access goes through `Ctx` only (D38); `RegistryClient` appears in
//! tests alone.
#![allow(dead_code)] // each test crate uses a subset

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pin_core::oci::{ImageRef, RegistryClient};
use pin_core::plugin::{DynPlugin, Finding, KindSet, Plugin, Selection};
use pin_core::report::Row;
use pin_core::run::{Ctx, ResolverEnv, RunOptions, UpdatePolicy, now_unix, pin_file};
use pin_helm::values::ValuesTarget;
use pin_helm::{Helm, HelmTarget, KINDS};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// The registry hosts the fake answers for; a values file under test names
/// no other host, so no test touches the network.
pub const MAPPED_HOSTS: [&str; 4] = ["docker.io", "registry-1.docker.io", "ghcr.io", "quay.io"];

fn fnv1a64(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The 64 lowercase hex characters the fake registry answers for
/// `{repo}:{reference}` (`repo` as the registry API names it:
/// `library/nginx`, not `nginx`).
pub fn hex_of(repo: &str, reference: &str) -> String {
    let key = format!("{repo}:{reference}");
    (0u8..4)
        .map(|k| {
            let h = fnv1a64(std::iter::once(k).chain(key.bytes()));
            format!("{:016x}", splitmix64(h))
        })
        .collect()
}

/// `sha256:<hex_of>`: what a pin of `{repo}:{reference}` writes.
pub fn digest_of(repo: &str, reference: &str) -> String {
    format!("sha256:{}", hex_of(repo, reference))
}

/// The tags the fake lists for `repo` (what `--update` may pick).
fn tags_of(repo: &str) -> &'static [&'static str] {
    match repo {
        "library/nginx" => &["1.25", "1.25.3", "1.27.0", "latest"],
        "library/alpine" => &["3.20", "3.21"],
        "bitnami/nginx" => &["1.25.3-debian-12-r0", "1.27.0-debian-12-r0"],
        "prometheus/alertmanager" => &["v0.28.1", "v0.29.0"],
        _ => &[],
    }
}

/// Manifests answer a digest derived from `repo:reference` (`mystery*` and
/// `missing*` repositories answer 404); tag lists are [`tags_of`].
struct FakeRegistry;

impl Respond for FakeRegistry {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let Some(rest) = req.url.path().strip_prefix("/v2/") else {
            return ResponseTemplate::new(404);
        };
        if let Some((repo, reference)) = rest.split_once("/manifests/") {
            let name = repo.rsplit('/').next().unwrap_or(repo);
            if name.starts_with("mystery") || name.starts_with("missing") {
                return ResponseTemplate::new(404);
            }
            return ResponseTemplate::new(200)
                .insert_header("docker-content-digest", digest_of(repo, reference));
        }
        if let Some(repo) = rest.strip_suffix("/tags/list") {
            return ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "tags": tags_of(repo) }));
        }
        ResponseTemplate::new(404)
    }
}

/// A fake registry plus the helpers that reach it through a `Ctx`.
pub struct Registry {
    pub server: MockServer,
}

impl Registry {
    pub async fn start() -> Self {
        let server = MockServer::start().await;
        Mock::given(path_regex(r"^/v2/.+$"))
            .respond_with(FakeRegistry)
            .mount(&server)
            .await;
        Self { server }
    }

    /// A client whose every mapped host is this server.
    pub fn client(&self) -> RegistryClient {
        RegistryClient::new(
            Default::default(),
            MAPPED_HOSTS
                .iter()
                .map(|h| (h.to_string(), self.server.uri()))
                .collect::<HashMap<_, _>>(),
        )
    }

    pub fn ctx(&self, update: UpdatePolicy) -> Ctx {
        self.ctx_with(update, self.client())
    }

    /// `ctx` over another client (e.g. one with a Hub base, release age).
    pub fn ctx_with(&self, update: UpdatePolicy, client: RegistryClient) -> Ctx {
        Ctx::new(update, now_unix(), ResolverEnv::default()).with_oci(Ok(client))
    }

    /// The findings of `text` as `values.yaml`, no update.
    pub async fn plan(&self, text: &str, sel: &Selection) -> Vec<Finding> {
        self.plan_with(&self.ctx(UpdatePolicy::for_tests()), text, sel)
            .await
    }

    /// `--update` (no release-age guard).
    pub async fn plan_update(&self, text: &str, sel: &Selection) -> Vec<Finding> {
        let update = UpdatePolicy {
            enabled: true,
            ..UpdatePolicy::for_tests()
        };
        self.plan_with(&self.ctx(update), text, sel).await
    }

    pub async fn plan_with(&self, ctx: &Ctx, text: &str, sel: &Selection) -> Vec<Finding> {
        Helm.plan(ctx, Path::new("values.yaml"), text, sel, 4)
            .await
            .expect("the values file parses")
    }

    /// How many requests the registry has seen.
    pub async fn requests(&self) -> usize {
        self.server
            .received_requests()
            .await
            .unwrap_or_default()
            .len()
    }
}

/// Every kind on, nothing ignored, the O2 default.
pub fn selection() -> Selection {
    Selection::from(KindSet::defaults(&KINDS))
}

// ---- fixtures (T15) ----

/// How a fixture is run: `pin` (default) or `--update`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Pin,
    Update,
}

impl Mode {
    pub fn policy(self) -> UpdatePolicy {
        UpdatePolicy {
            enabled: self == Mode::Update,
            ..UpdatePolicy::for_tests()
        }
    }
}

/// One fixture of `tests/fixtures/`.
pub struct Fixture {
    pub stem: &'static str,
    pub mode: Mode,
    pub text: String,
}

/// Every fixture with the mode it is run in (`update.yaml` with `--update`).
pub fn fixtures() -> Vec<Fixture> {
    [
        ("strings", Mode::Pin),
        ("maps", Mode::Pin),
        ("multidoc", Mode::Pin),
        ("crlf", Mode::Pin),
        ("templated", Mode::Pin),
        ("blocks", Mode::Pin),
        ("continued", Mode::Pin),
        ("update", Mode::Update),
    ]
    .into_iter()
    .map(|(stem, mode)| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(format!("{stem}.yaml"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        Fixture { stem, mode, text }
    })
    .collect()
}

/// A scratch copy of `text` under the target tmp dir (never the repo tree).
pub fn scratch(tag: &str, stem: &str, text: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("pin-helm-{tag}-{stem}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(format!("{stem}.yaml"));
    std::fs::write(&p, text).unwrap();
    p
}

/// One run of a fixture text through `pin_file`.
pub struct Run {
    /// The text that was run.
    pub before: String,
    /// The file after the run.
    pub after: String,
    /// What `plan` found (the edits behind the written file).
    pub findings: Vec<Finding>,
    /// The rows `pin_file` reported.
    pub rows: Vec<Row>,
}

impl Registry {
    /// Run `text` through `pin_file` in `mode` on a scratch copy, and plan
    /// it once more for the findings. Panics when `text` names a registry
    /// host the fake does not serve (it would reach the network).
    pub async fn run(&self, tag: &str, stem: &str, mode: Mode, text: &str) -> Run {
        let sel = selection();
        let targets = Helm
            .scan(Path::new("values.yaml"), text, &sel.kinds)
            .expect("the fixture parses");
        for t in &targets {
            let reference = match t {
                HelmTarget::Values(ValuesTarget::Inline { value, .. }) => value,
                HelmTarget::Values(ValuesTarget::Map(m)) => &m.reference,
                HelmTarget::Values(ValuesTarget::Skip { .. }) | HelmTarget::Dep(_) => continue,
            };
            let host = ImageRef::parse(reference).map(|r| r.host_str().to_string());
            assert!(
                host.as_deref().is_ok_and(|h| MAPPED_HOSTS.contains(&h)),
                "{stem}: {reference} is on a host the fake does not serve"
            );
        }
        let findings = self.plan_with(&self.ctx(mode.policy()), text, &sel).await;
        let path = scratch(tag, stem, text);
        let options = RunOptions {
            dry_run: false,
            check: false,
            concurrency: 4,
        };
        let rows = pin_file(
            &Helm,
            &self.ctx(mode.policy()),
            &path,
            &path.display().to_string(),
            &sel,
            &options,
        )
        .await
        .expect("pin_file runs");
        let after = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        Run {
            before: text.to_string(),
            after,
            findings,
            rows,
        }
    }
}
