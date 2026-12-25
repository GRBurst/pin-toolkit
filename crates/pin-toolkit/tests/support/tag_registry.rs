//! A registry stub that lives over the runs of one test (V1e1d.T24–T28):
//! one digest per repository, tag and build, so a test can rebuild a tag,
//! retag, drop or break one, or see the manifest requests of its runs. Include it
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

/// What became of an image (`repo:tag`) not listed here: built once.
#[derive(Clone)]
enum State {
    /// Pushed again this many times.
    Built(u32),
    /// A second tag of this image: the same digest.
    TagOf(String),
    /// Answers this HTTP status.
    Refused(u16),
}

type Images = Arc<Mutex<BTreeMap<String, State>>>;

/// The stub. Every tag of every repository is served unless [`Self::refuse`]d.
pub struct TagRegistry {
    server: MockServer,
    images: Images,
}

/// The digest `image` is served with, or the status it is refused with.
fn served(images: &BTreeMap<String, State>, image: &str) -> Result<String, u16> {
    let build = match images.get(image) {
        None => 0,
        Some(State::Built(n)) => *n,
        Some(State::TagOf(other)) => return served(images, other),
        Some(State::Refused(status)) => return Err(*status),
    };
    let again = if build == 0 {
        String::new()
    } else {
        format!("#{build}")
    };
    Ok(manifest_digest(format!("{REG}/{image}{again}").as_bytes()))
}

struct Manifests(Images);

impl Respond for Manifests {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let image = req.url.path().strip_prefix("/v2/").and_then(|rest| {
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(format!("{repo}:{tag}"))
        });
        let served = image.map(|i| served(&self.0.lock().unwrap(), &i));
        match served.unwrap_or(Err(404)) {
            Ok(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            Err(status) => ResponseTemplate::new(status),
        }
    }
}

impl TagRegistry {
    pub async fn start() -> Self {
        let server = MockServer::start().await;
        let images = Images::default();
        Mock::given(any())
            .respond_with(Manifests(images.clone()))
            .mount(&server)
            .await;
        Self { server, images }
    }

    /// The digest `repo:tag` is served with now.
    pub fn digest(&self, image: &str) -> String {
        served(&self.images.lock().unwrap(), image).expect("image is refused")
    }

    fn set(&self, image: &str, state: State) {
        self.images.lock().unwrap().insert(image.to_string(), state);
    }

    /// `repo:tag` is pushed again: the tag moves to another digest.
    pub fn rebuild(&self, image: &str) {
        let n = match self.images.lock().unwrap().get(image) {
            Some(State::Built(n)) => *n,
            _ => 0,
        };
        self.set(image, State::Built(n + 1));
    }

    /// `repo:tag` is now a second tag of the image `of`.
    pub fn tag(&self, image: &str, of: &str) {
        self.set(image, State::TagOf(of.to_string()));
    }

    /// `repo:tag` answers `status` from now on.
    pub fn refuse(&self, image: &str, status: u16) {
        self.set(image, State::Refused(status));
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
