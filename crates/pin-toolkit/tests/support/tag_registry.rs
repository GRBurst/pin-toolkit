//! A registry stub that lives over the runs of one test (V1e1d.T24–T28):
//! one digest per repository, tag and build, so a test can rebuild a tag,
//! drop one, or count the manifest requests between two runs. Include it
//! beside `mod support;`.

#![allow(dead_code)] // every test binary uses a different subset

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use pin_core::oci::manifest_digest;
use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

/// The one registry host of the fixtures.
pub const REG: &str = "reg.example.com";

/// What an image (`repo:tag`) is: built `n` times, or gone (`None`).
type Builds = Arc<Mutex<BTreeMap<String, Option<u32>>>>;

/// The stub. Every tag of every repository is served unless [`Self::remove`]d.
pub struct TagRegistry {
    server: MockServer,
    builds: Builds,
}

fn digest(image: &str, build: u32) -> String {
    let again = if build == 0 {
        String::new()
    } else {
        format!("#{build}")
    };
    manifest_digest(format!("{REG}/{image}{again}").as_bytes())
}

struct Manifests(Builds);

impl Respond for Manifests {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let image = req.url.path().strip_prefix("/v2/").and_then(|rest| {
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(format!("{repo}:{tag}"))
        });
        let build = |i: &String| *self.0.lock().unwrap().get(i).unwrap_or(&Some(0));
        match image.and_then(|i| build(&i).map(|n| digest(&i, n))) {
            Some(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            None => ResponseTemplate::new(404),
        }
    }
}

impl TagRegistry {
    pub async fn start() -> Self {
        let server = MockServer::start().await;
        let builds = Builds::default();
        Mock::given(any())
            .respond_with(Manifests(builds.clone()))
            .mount(&server)
            .await;
        Self { server, builds }
    }

    /// The digest `repo:tag` is served with now.
    pub fn digest(&self, image: &str) -> String {
        let build = *self.builds.lock().unwrap().get(image).unwrap_or(&Some(0));
        digest(image, build.expect("image was removed"))
    }

    /// `repo:tag` is pushed again: the tag moves to another digest.
    pub fn rebuild(&self, image: &str) {
        let mut builds = self.builds.lock().unwrap();
        let n = builds.entry(image.to_string()).or_insert(Some(0));
        *n = Some(n.unwrap_or(0) + 1);
    }

    /// `repo:tag` answers 404 from now on.
    pub fn remove(&self, image: &str) {
        self.builds.lock().unwrap().insert(image.to_string(), None);
    }

    /// The manifests asked for so far (`repo:tag`), one entry per request,
    /// sorted.
    pub async fn requests(&self) -> Vec<String> {
        let seen = self.server.received_requests().await.unwrap();
        let mut asked: Vec<String> = seen
            .iter()
            .map(|r| {
                let path = r.url.path().trim_start_matches("/v2/");
                path.replacen("/manifests/", ":", 1)
            })
            .collect();
        asked.sort();
        asked
    }

    /// `pin-toolkit <args>` in `root` against this stub ([`REG`]; GitLab
    /// answers 404).
    pub async fn run(&self, root: &Path, args: &[&str]) -> Output {
        let argv: Vec<&str> = ["pin-toolkit"].iter().chain(args).copied().collect();
        let uri = self.server.uri();
        let tune = move |env: &mut ResolverEnv| {
            env.base_urls.registry.insert(REG.to_string(), uri.clone());
            let gitlab = format!("{uri}/gitlab");
            env.base_urls
                .gitlab
                .insert("gitlab.com".to_string(), gitlab);
        };
        crate::support::run_tuned(root, &argv, &[], tune).await
    }
}
