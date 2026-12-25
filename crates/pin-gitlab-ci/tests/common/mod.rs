//! Shared harness for the fixture snapshot/property tests (M5a): hash-driven
//! fake registry + fake GitLab, the fixture list, a run helper and the
//! normalisers that make reports snapshot-stable.
#![allow(dead_code)] // each test crate uses a subset

pub mod driver;

use std::path::{Path, PathBuf};

use pin_core::edit::{Splice, apply, coalesce_comments, version_comment};
use pin_core::gitlab::GitLabClient;
use pin_core::oci::chart::is_helm_exact;
use pin_core::oci::{ChartRef, ImageRef, RegistryClient, manifest_digest};
use pin_core::plugin::{DynPlugin, Finding, KindSet};
use pin_core::report::{Report, Row, Status};
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy, now_unix};
use pin_core::text::LineIndex;
use pin_gitlab_ci::discover::{HelmVersion, PinTarget, discover};
use pin_gitlab_ci::{GitlabCi, KINDS};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use driver::{PinOptions, pin_files};

/// Registry hosts the fake registry answers for. Fixtures must stay within
/// this set (checked in [`pin_once`]) so no test ever touches the network.
pub const MAPPED_HOSTS: [&str; 2] = ["docker.io", "ghcr.io"];

pub struct Fakes {
    pub registry: MockServer,
    pub gitlab: MockServer,
}

pub async fn start_fakes() -> Fakes {
    let registry = MockServer::start().await;
    Mock::given(path_regex(r"^/v2/.+$"))
        .respond_with(FakeRegistry)
        .mount(&registry)
        .await;
    let gitlab = MockServer::start().await;
    Mock::given(path_regex(r"^/projects/.+$"))
        .respond_with(FakeGitLab)
        .mount(&gitlab)
        .await;
    Fakes { registry, gitlab }
}

pub fn registry_client(f: &Fakes) -> RegistryClient {
    RegistryClient::new(
        Default::default(),
        MAPPED_HOSTS
            .iter()
            .map(|h| (h.to_string(), f.registry.uri()))
            .collect(),
    )
}

pub fn gitlab_client(f: &Fakes) -> GitLabClient {
    GitLabClient::new(f.gitlab.uri(), None, false)
}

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

/// Deterministic lowercase hex of `len` (≤ 64) characters derived from `key`:
/// four blocks of `splitmix64(fnv1a64([k] ⧺ key))`, each as `{:016x}`.
pub fn fake_hex(key: &str, len: usize) -> String {
    assert!(len <= 64, "fake_hex: len {len} > 64");
    let mut out = String::with_capacity(64);
    for k in 0u8..4 {
        let h = fnv1a64(std::iter::once(k).chain(key.bytes()));
        out.push_str(&format!("{:016x}", splitmix64(h)));
    }
    out.truncate(len);
    out
}

/// Tags of the fake chart repo `org/charts/{n}` (§G.3); empty for others.
pub fn fake_chart_tags(n: &str) -> Vec<&'static str> {
    match n {
        "app" => vec![
            "0.9.0",
            "1.0.0",
            "1.1.0",
            "1.2.0",
            "2.0.0",
            "1.3.0-rc.1",
            "v1.9.0",
            "latest",
            "1.1.1_build.5",
        ],
        "lib" => vec!["0.1.0"],
        "notachart" | "indexed" | "badheader" => vec!["1.0.0"],
        "nostable" => vec!["1.0.0-rc.1", "latest"],
        _ => vec![],
    }
}

/// The chart manifest body of the fake `org/charts/{n}` at reference `r`
/// (§G.3: exact bytes, no whitespace).
pub fn chart_manifest(n: &str, r: &str) -> String {
    match n {
        "indexed" => {
            r#"{"schemaVersion":2,"mediaType":"application/vnd.oci.image.index.v1+json","manifests":[]}"#
                .to_string()
        }
        _ => {
            let config = if n == "notachart" {
                "application/vnd.oci.image.config.v1+json"
            } else {
                "application/vnd.cncf.helm.config.v1+json"
            };
            format!(
                r#"{{"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json","config":{{"mediaType":"{config}","digest":"sha256:{}","size":123}},"layers":[{{"mediaType":"application/vnd.cncf.helm.chart.content.v1.tar+gzip","digest":"sha256:{}","size":456}}]}}"#,
                fake_hex(&format!("cfg {n}:{r}"), 64),
                fake_hex(&format!("layer {n}:{r}"), 64)
            )
        }
    }
}

/// `sha256:` of [`chart_manifest`]: what a chart pin writes.
pub fn chart_digest_of(n: &str, r: &str) -> String {
    manifest_digest(chart_manifest(n, r).as_bytes())
}

/// The answer for a chart manifest request (GET or HEAD) of `org/charts/{n}`:
/// 404 unless the reference is a listed tag, verbatim, and the OCI manifest
/// type is accepted (ghcr answers a docker-only Accept with 404).
fn chart_manifest_response(req: &Request, n: &str, reference: &str) -> ResponseTemplate {
    let accepts_oci = req
        .headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|a| a.contains("application/vnd.oci.image.manifest.v1+json"));
    if !accepts_oci || !fake_chart_tags(n).contains(&reference) {
        return ResponseTemplate::new(404);
    }
    let body = chart_manifest(n, reference);
    let digest = if n == "badheader" {
        format!("sha256:{}", "0".repeat(64))
    } else {
        manifest_digest(body.as_bytes())
    };
    ResponseTemplate::new(200)
        .insert_header("docker-content-digest", digest)
        .set_body_string(body)
}

/// Registry fake. Manifests: `mystery*`/`missing*` repos → 404, everything
/// else answers a digest derived from `repo:ref`. Tag lists: fixed per repo.
struct FakeRegistry;

impl Respond for FakeRegistry {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let Some(rest) = path.strip_prefix("/v2/") else {
            return ResponseTemplate::new(404);
        };
        if let Some((repo, reference)) = rest.split_once("/manifests/") {
            let name = repo.rsplit('/').next().unwrap_or(repo);
            if name.starts_with("mystery") || name.starts_with("missing") {
                return ResponseTemplate::new(404);
            }
            if let Some(n) = repo.strip_prefix("org/charts/") {
                return chart_manifest_response(req, n, reference);
            }
            let digest = format!("sha256:{}", fake_hex(&format!("{repo}:{reference}"), 64));
            return ResponseTemplate::new(200).insert_header("docker-content-digest", digest);
        }
        if let Some(repo) = rest.strip_suffix("/tags/list") {
            if let Some(n) = repo.strip_prefix("org/charts/") {
                return ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "tags": fake_chart_tags(n) }));
            }
            let tags: &[&str] = match repo {
                "library/alpine" => &["3.16", "3.20", "3.24"],
                "org/img" => &["v1"],
                _ => &[],
            };
            return ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tags": tags }));
        }
        ResponseTemplate::new(404)
    }
}

/// GitLab fake: `/projects/{p}/repository/{tags|branches}/{ref}`. Projects
/// starting `g%2Fmissing` 404; tag-looking refs (digit first, or `v` +
/// digit) exist only as tags, everything else only as branches.
/// Tag lists (M4b-2): `/projects/{p}/repository/tags?page=&per_page=` from
/// [`fake_tag_list`], paged with `x-next-page` (empty on the last page);
/// `g%2Fbroken` → 500. Each tag item carries `commit.committed_date` from
/// [`fake_commit_date`] (M4b-3). Release lists (M4b-3):
/// `/projects/{p}/releases?page=&per_page=` from [`fake_releases`], paged
/// the same way; `g%2Fbrokenrel` → 500; any other project `[]`.
struct FakeGitLab;

/// A tag date old enough for any test (`created_at`).
pub const TAG_OLD: &str = "2020-01-01T00:00:00Z";
/// A tag date in the far future: never old enough with a real `now`.
pub const TAG_YOUNG: &str = "2999-01-01T00:00:00.000+02:00";

/// The fake tag list of project `p` (URL-encoded) as (name, `created_at`;
/// `None` = lightweight tag), in list order (spec plan M4b-2 §G.4, plus
/// `g%2Flight`). Every
/// tag's commit id is `fake_hex("{p}@{name}", 40)`, as the single-tag endpoint.
pub fn fake_tag_list(p: &str) -> Vec<(String, Option<&'static str>)> {
    let fixed: &[(&str, Option<&'static str>)] = match p {
        "g%2Fp" => &[
            ("1.0.0", Some(TAG_OLD)),
            ("1.1.0", Some(TAG_OLD)),
            ("1.2.0", Some(TAG_YOUNG)),
            ("2.0.0", Some(TAG_OLD)),
            ("1.3.0beta1", Some(TAG_OLD)),
            ("1.2.0-alpine", Some(TAG_OLD)),
        ],
        "g%2Fv" => &[
            ("v1.2.3", Some(TAG_OLD)),
            ("v1.3.0", None),
            ("v1.4.0", Some(TAG_YOUNG)),
            ("v2.0.0", Some(TAG_OLD)),
        ],
        // M4b-2 T11: the newest candidate of 1.0.0 is a lightweight tag
        // (the "release age unknown" reason needs that; in g%2Fv the newest
        // candidate v1.4.0 is dated).
        "g%2Flight" => &[("1.0.0", Some(TAG_OLD)), ("1.1.0", None)],
        "g%2Fmany" => {
            return (0..250)
                .map(|i| (format!("3.0.{i}"), Some(TAG_OLD)))
                .collect();
        }
        // M4b-3 §G.5: lightweight candidates dated by a release or the
        // commit date (see `fake_releases`, `fake_commit_date`).
        "g%2Frel" => &[
            ("1.0.0", Some(TAG_OLD)),
            ("1.1.0", None),
            ("1.2.0", None),
            ("1.3.0", None),
            ("1.4.0", None),
        ],
        "g%2Fbrokenrel" => &[("1.0.0", Some(TAG_OLD)), ("1.1.0", None)],
        // M4b-3, T13 review M1: an annotated 1.1.0 whose tagger date is
        // backdated (OLD) but whose release was created recently (YOUNG).
        "g%2Fbackdated" => &[("1.0.0", Some(TAG_OLD)), ("1.1.0", Some(TAG_OLD))],
        _ => &[],
    };
    fixed.iter().map(|(n, d)| (n.to_string(), *d)).collect()
}

/// An old release `created_at` before [`TAG_OLD`], so a release whose
/// `released_at` is `TAG_OLD` dates by `released_at` (the max).
pub const REL_OLDER: &str = "2019-06-01T00:00:00Z";

/// The fake `commit.committed_date` of tag `name` in project `p` (M4b-3
/// §G.5): `g%2Frel` 1.1.0/1.3.0/1.4.0 → [`TAG_YOUNG`] (1.1.0 differs from
/// §G.5, which has OLD: its release dates it OLD, so a commit date ranked
/// before the release would show), everything else [`TAG_OLD`].
pub fn fake_commit_date(p: &str, name: &str) -> &'static str {
    match (p, name) {
        ("g%2Frel", "1.1.0" | "1.3.0" | "1.4.0") => TAG_YOUNG,
        _ => TAG_OLD,
    }
}

/// The fake release list of project `p` as (`tag_name`, `created_at`,
/// `released_at`) in list order (M4b-3 §G.5): `g%2Frel` 1.1.0 (older than
/// OLD, OLD: dated OLD by `released_at`), 1.2.0 (YOUNG, OLD: a backdated
/// historical release); `g%2Fbackdated` 1.1.0 (YOUNG, OLD). Every other
/// project has none.
pub fn fake_releases(p: &str) -> Vec<(&'static str, Option<&'static str>, Option<&'static str>)> {
    match p {
        "g%2Frel" => vec![
            ("1.2.0", Some(TAG_YOUNG), Some(TAG_OLD)),
            ("1.1.0", Some(REL_OLDER), Some(TAG_OLD)),
        ],
        "g%2Fbackdated" => vec![("1.1.0", Some(TAG_YOUNG), Some(TAG_OLD))],
        _ => Vec::new(),
    }
}

/// Page `page` of `all` (`per_page` items) with `x-next-page` (empty on
/// the last page), as GitLab pages its lists.
fn fake_page(req: &Request, all: Vec<serde_json::Value>) -> ResponseTemplate {
    let q = |k: &str| {
        req.url
            .query_pairs()
            .find(|(n, _)| n == k)
            .and_then(|(_, v)| v.parse::<usize>().ok())
    };
    let page = q("page").unwrap_or(1).max(1);
    let per_page = q("per_page").unwrap_or(20).max(1);
    let next = if page * per_page < all.len() {
        (page + 1).to_string()
    } else {
        String::new()
    };
    let items: Vec<serde_json::Value> = all
        .into_iter()
        .skip((page - 1) * per_page)
        .take(per_page)
        .collect();
    ResponseTemplate::new(200)
        .insert_header("x-next-page", next)
        .set_body_json(items)
}

fn fake_release_page(req: &Request, p: &str) -> ResponseTemplate {
    if p == "g%2Fbrokenrel" {
        return ResponseTemplate::new(500);
    }
    let all = fake_releases(p)
        .into_iter()
        .map(|(tag, created, released)| {
            serde_json::json!({
                "tag_name": tag,
                "created_at": created,
                "released_at": released,
            })
        })
        .collect();
    fake_page(req, all)
}

fn fake_tag_page(req: &Request, p: &str) -> ResponseTemplate {
    if p == "g%2Fbroken" {
        return ResponseTemplate::new(500);
    }
    let all = fake_tag_list(p)
        .iter()
        .map(|(name, created)| {
            serde_json::json!({
                "name": name,
                "commit": {
                    "id": fake_hex(&format!("{p}@{name}"), 40),
                    "committed_date": fake_commit_date(p, name),
                },
                "created_at": created,
            })
        })
        .collect();
    fake_page(req, all)
}

fn tagish(r: &str) -> bool {
    let mut c = r.chars();
    match c.next() {
        Some(ch) if ch.is_ascii_digit() => true,
        Some('v') => c.next().is_some_and(|ch| ch.is_ascii_digit()),
        _ => false,
    }
}

impl Respond for FakeGitLab {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let parts: Vec<&str> = path.split('/').collect(); // "", projects, p, repository, kind, ref
        if let [_, "projects", p, "repository", "tags"] = parts[..] {
            if p.starts_with("g%2Fmissing") {
                return ResponseTemplate::new(404);
            }
            return fake_tag_page(req, p);
        }
        if let [_, "projects", p, "releases"] = parts[..] {
            if p.starts_with("g%2Fmissing") {
                return ResponseTemplate::new(404);
            }
            return fake_release_page(req, p);
        }
        let [_, "projects", p, "repository", kind, r] = parts[..] else {
            return ResponseTemplate::new(404);
        };
        if p.starts_with("g%2Fmissing") {
            return ResponseTemplate::new(404);
        }
        let exists = match kind {
            "tags" => tagish(r),
            "branches" => !tagish(r),
            _ => false,
        };
        if !exists {
            return ResponseTemplate::new(404);
        }
        let id = fake_hex(&format!("{p}@{r}"), 40);
        ResponseTemplate::new(200).set_body_json(serde_json::json!({ "commit": { "id": id } }))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Mode {
    Pin,
    Update,
}

impl Mode {
    pub fn tag(self) -> &'static str {
        match self {
            Mode::Pin => "pin",
            Mode::Update => "update",
        }
    }
}

pub struct Fixture {
    pub name: String,
    pub stem: String,
    pub text: String,
}

/// The pin-gitlab-ci fixture directory, reachable from every crate that
/// mounts this harness (pin-toolkit via `#[path]`).
pub const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../pin-gitlab-ci/tests/fixtures"
);

/// Every `pin-gitlab-ci/tests/fixtures/*.yml`, sorted by file name.
pub fn fixtures() -> Vec<Fixture> {
    let dir = Path::new(FIXTURES);
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".yml"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let text = std::fs::read_to_string(dir.join(&name)).unwrap();
            let stem = name.trim_end_matches(".yml").to_string();
            Fixture { name, stem, text }
        })
        .collect()
}

/// `pin` for every fixture, plus `update` for `ci-update*` fixtures.
pub fn modes(name: &str) -> Vec<Mode> {
    let mut m = vec![Mode::Pin];
    if name.starts_with("ci-update") {
        m.push(Mode::Update);
    }
    m
}

/// Copy the fixture bytes to `.tmp/fixture-{tag}-{stem}-{mode}-{pid}/{name}`
/// (gitignored scratch under the crate root); returns the file path.
pub fn scratch_copy(fx: &Fixture, mode: Mode, tag: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        ".tmp/fixture-{tag}-{}-{}-{}",
        fx.stem,
        mode.tag(),
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(&fx.name);
    std::fs::write(&p, &fx.text).unwrap();
    p
}

/// Run `pin_files` over `path` against the fakes. Panics when the file holds
/// an image or a non-templated chart on a registry host the fakes do not
/// serve (it would hit the network).
pub async fn pin_once(f: &Fakes, path: &Path, mode: Mode) -> Report {
    let text = std::fs::read_to_string(path).unwrap();
    for t in discover(&text).expect("fixture parses") {
        let host = match &t {
            PinTarget::Image { .. } => ImageRef::parse(t.value())
                .ok()
                .map(|r| r.host_str().to_string()),
            PinTarget::HelmOci { value, .. } if !value.contains(['$', '`']) => {
                ChartRef::parse(value).ok().map(|c| c.host)
            }
            _ => None,
        };
        if let Some(host) = host
            && !MAPPED_HOSTS.contains(&host.as_str())
        {
            panic!(
                "fixture {}: unmapped registry host {host} (would hit the network)",
                path.file_name().unwrap().to_string_lossy(),
            );
        }
    }
    let opts = PinOptions {
        concurrency: 4,
        update: matches!(mode, Mode::Update),
        ..Default::default()
    };
    pin_files(
        &[path.to_path_buf()],
        &opts,
        &registry_client(f),
        &gitlab_client(f),
    )
    .await
    .unwrap()
}

/// Every row's `file` set to `name` (scratch paths carry the PID).
pub fn normalized(report: Report, name: &str) -> Report {
    let mut rows = report.results;
    for r in &mut rows {
        r.file = name.to_string();
    }
    Report::new(rows)
}

/// `127.0.0.1:<digits>` → `127.0.0.1:[PORT]` (mock ports are random).
pub fn redact(s: &str) -> String {
    const PREFIX: &str = "127.0.0.1:";
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(PREFIX) {
        let after = &rest[i + PREFIX.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        out.push_str(&rest[..i + PREFIX.len()]);
        if digits > 0 {
            out.push_str("[PORT]");
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

/// Make `\r` and a missing final newline visible; insta normalises both.
pub fn visible(text: &str) -> String {
    let mut out = text.replace('\r', "␍");
    if !text.ends_with('\n') {
        out.push_str("\n[no newline at end of file]");
    }
    out
}

/// Insertion found on one line: byte position in the O line and the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Insertion {
    pub at: usize,
    pub text: String,
}

/// Compare one edited line against its original modulo the rows on it:
/// revert every row (`new` → `old`, once, in report order), then the rest
/// must equal the original or the original plus ONE inserted trailing
/// comment (`"  # …"`, no newline) — which needs a row on the line —
/// or, with an `updated` row on the line, the original with its version
/// comment item replaced (M4b-2: an updated pinned ref rewrites its
/// comment item; both sides single items). When that fails, ONE of
/// `swaps` (`(new, old)`, M7: an updated chart's `--version` token, which
/// may sit on another line than its row) is reverted first, once.
/// `Err` describes the mismatch (without a swap).
pub fn line_diff(
    o_line: &str,
    e_line: &str,
    rows: &[&Row],
    swaps: &[(String, String)],
) -> Result<Option<Insertion>, String> {
    let plain = line_diff_one(o_line, e_line, rows, None);
    if plain.is_ok() {
        return plain;
    }
    swaps
        .iter()
        .find_map(|s| line_diff_one(o_line, e_line, rows, Some(s)).ok())
        .map_or(plain, Ok)
}

/// [`line_diff`] with at most one version swap reverted after the rows.
fn line_diff_one(
    o_line: &str,
    e_line: &str,
    rows: &[&Row],
    swap: Option<&(String, String)>,
) -> Result<Option<Insertion>, String> {
    let mut l = e_line.to_string();
    for r in rows {
        let new = r.new.as_deref().ok_or("row without `new`")?;
        if !l.contains(new) {
            return Err(format!("row `new` {new:?} not in edited line {e_line:?}"));
        }
        l = l.replacen(new, &r.old, 1);
    }
    if let Some((new, old)) = swap {
        if !l.contains(new.as_str()) {
            return Err(format!("swap {new:?} not in edited line {e_line:?}"));
        }
        l = l.replacen(new.as_str(), old, 1);
    }
    if l == o_line || comment_item_replaced(o_line, &l, rows) {
        return Ok(None);
    }
    let mut p = l
        .bytes()
        .zip(o_line.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !(l.is_char_boundary(p) && o_line.is_char_boundary(p)) {
        p -= 1;
    }
    let describe = || format!("original {o_line:?}, edited {e_line:?}, reverted {l:?}");
    let k = l.len().checked_sub(o_line.len()).ok_or_else(describe)?;
    let s = &l[p..p + k];
    if !rows.is_empty() && s.starts_with("  # ") && !s.contains('\n') && l[p + k..] == o_line[p..] {
        Ok(Some(Insertion {
            at: p,
            text: s.to_string(),
        }))
    } else {
        Err(describe())
    }
}

/// `l` (an edited line with its rows reverted) differs from `o_line` only in
/// the version comment item after an `updated` row's token (both single
/// items, [`version_comment`]).
fn comment_item_replaced(o_line: &str, l: &str, rows: &[&Row]) -> bool {
    rows.iter()
        .filter(|r| r.status == Status::Updated)
        .any(|r| {
            let Some(end) = o_line.find(&r.old).map(|s| s + r.old.len()) else {
                return false;
            };
            let item = |s: &str| version_comment(s, &LineIndex::new(s), 0, end);
            match (item(o_line), item(l)) {
                (Some(a), Some(b)) => {
                    o_line[..a.start] == l[..b.start] && o_line[a.end..] == l[b.end..]
                }
                _ => false,
            }
        })
}

/// The `(new, old)` version swaps of the helm-oci rows, from their reasons:
/// `--version {old} -> {new}` of an `updated` row, or of a `pinned` one whose
/// `old` is a version range (C5, M8b); or, `updated` only, the moved form
/// `tag moved: {old} was …; updated to {new}` (M7.T23: the moved reason
/// replaces the `--version` one).
pub fn helm_version_swaps(rows: &[&Row]) -> Vec<(String, String)> {
    rows.iter()
        .filter(|r| r.kind == pin_gitlab_ci::HELM_OCI)
        .filter_map(|r| {
            let reason = r.reason.as_deref()?;
            let flag = reason
                .strip_prefix("--version ")
                .and_then(|rest| rest.split_once(" -> "));
            let (old, new) = match (r.status, flag) {
                (Status::Updated, Some(swap)) => swap,
                (Status::Updated, None) => {
                    let rest = reason.strip_prefix("tag moved: ")?;
                    let (old, _) = rest.split_once(" was ")?;
                    (old, rest.rsplit_once("; updated to ")?.1)
                }
                (Status::Pinned, Some((old, new))) if !is_helm_exact(old) => (old, new),
                _ => return None,
            };
            Some((new.to_string(), old.to_string()))
        })
        .collect()
}

/// Edits touch only reference bytes: same line count, and every line passes
/// [`line_diff`] against the rows (pinned/updated) reported for it and the
/// file's [`helm_version_swaps`]. Returns the insertion found on each line.
pub fn check_byte_exact(
    o: &str,
    e: &str,
    report: &Report,
) -> Result<Vec<Option<Insertion>>, String> {
    check_lines(o, e, &report.results)
}

/// [`check_byte_exact`] over report rows. N6: a version swap is taken only
/// from a row whose line is this line or whose shell command continues onto
/// it (every line from the row's to this one ends in a backslash), so a swap
/// on an unrelated line does not pass.
pub fn check_lines(o: &str, e: &str, results: &[Row]) -> Result<Vec<Option<Insertion>>, String> {
    let ol: Vec<&str> = o.split_inclusive('\n').collect();
    let el: Vec<&str> = e.split_inclusive('\n').collect();
    if ol.len() != el.len() {
        return Err(format!("line count {} -> {}", ol.len(), el.len()));
    }
    let continues =
        |from: usize, to: usize| (from..to).all(|k| ol[k - 1].trim_end().ends_with('\\'));
    let mut out = Vec::with_capacity(ol.len());
    for (i, (o_line, e_line)) in ol.iter().zip(&el).enumerate() {
        let rows: Vec<&Row> = results
            .iter()
            .filter(|r| {
                r.line == i + 1 && (r.status == Status::Pinned || r.status == Status::Updated)
            })
            .collect();
        let reach: Vec<&Row> = results
            .iter()
            .filter(|r| {
                r.line >= 1 && r.line <= i + 1 && (r.line == i + 1 || continues(r.line, i + 1))
            })
            .collect();
        let swaps = helm_version_swaps(&reach);
        out.push(
            line_diff(o_line, e_line, &rows, &swaps).map_err(|m| format!("line {}: {m}", i + 1))?,
        );
    }
    Ok(out)
}

/// A second run edits nothing: file unchanged, no row pinned/updated, and
/// every previously pinned/updated/ok reference is now `ok`.
pub fn check_idempotent(r1: &Report, e1: &str, r2: &Report, e2: &str) -> Result<(), String> {
    if e1 != e2 {
        return Err("second run changed the file".to_string());
    }
    if let Some(r) = r2
        .results
        .iter()
        .find(|r| r.status == Status::Pinned || r.status == Status::Updated)
    {
        return Err(format!(
            "second run {} line {} {:?}",
            r.status, r.line, r.old
        ));
    }
    let settled = |r: &Row| matches!(r.status.as_str(), "pinned" | "updated" | "ok");
    let before = r1.results.iter().filter(|r| settled(r)).count();
    let after = r2.results.iter().filter(|r| r.status == Status::Ok).count();
    if before != after {
        return Err(format!(
            "ok rows: {before} after run 1, {after} after run 2"
        ));
    }
    Ok(())
}

/// P-crlf (R2, C12): every CRLF line of `o` stays CRLF in `e`, and its
/// inserted comment (from [`check_byte_exact`]) sits before the `\r\n`.
pub fn check_crlf(o: &str, e: &str, ins: &[Option<Insertion>]) -> Result<(), String> {
    let lines = o.split_inclusive('\n').zip(e.split_inclusive('\n'));
    for (i, ((o_line, e_line), ins)) in lines.zip(ins).enumerate() {
        if !o_line.ends_with("\r\n") {
            continue;
        }
        if !e_line.ends_with("\r\n") {
            return Err(format!("line {}: CRLF lost in {e_line:?}", i + 1));
        }
        if let Some(s) = ins
            && s.at > o_line.len() - 2
        {
            return Err(format!(
                "line {}: comment {:?} inside \\r\\n",
                i + 1,
                s.text
            ));
        }
    }
    Ok(())
}

/// P-comment-present (R2, C12): a line with a pinned component/include row
/// (`new` without `@sha256:`) gets an inserted comment (insertions from
/// [`check_byte_exact`]), also when the original line already has a comment
/// (M4b-2, G1 review M2). A re-pin row (`old` already a commit SHA) writes
/// no comment: its version comment is already there.
pub fn check_comments_present(
    o: &str,
    report: &Report,
    ins: &[Option<Insertion>],
) -> Result<(), String> {
    let repin = |old: &str| {
        let old = old.trim_matches(['"', '\'']);
        pin_core::git::is_commit_sha(old.rsplit_once('@').map_or(old, |(_, v)| v))
    };
    for (i, (o_line, ins)) in o.split_inclusive('\n').zip(ins).enumerate() {
        let needs = report.results.iter().any(|r| {
            r.line == i + 1
                && r.status == Status::Pinned
                && r.new.as_deref().is_some_and(|n| !n.contains("@sha256:"))
                && !repin(&r.old)
        });
        if needs && ins.is_none() {
            return Err(format!(
                "line {}: pinned ref without comment: {o_line:?}",
                i + 1
            ));
        }
    }
    Ok(())
}

/// The findings the plugin plans for `text` (no file is read or written),
/// resolved against the fakes with the same policy [`pin_once`] uses.
pub async fn plan_once(f: &Fakes, name: &str, text: &str, mode: Mode) -> Vec<Finding> {
    let update = UpdatePolicy {
        enabled: matches!(mode, Mode::Update),
        ..UpdatePolicy::for_tests()
    };
    let env = ResolverEnv::default();
    let ctx = Ctx::new(update, now_unix(), env)
        .with_oci(Ok(registry_client(f)))
        .with_gitlab("gitlab.com", Ok(gitlab_client(f)));
    GitlabCi
        .plan(
            &ctx,
            Path::new(name),
            text,
            &KindSet::defaults(&KINDS).into(),
            4,
        )
        .await
        .unwrap()
}

/// P-span (review L7): the edits of `findings` are tied to the spans
/// `discover(o)` reports, then must produce `e1`.
///
/// - an edited finding has exactly one replacement that is exactly the span
///   of a discovered target on the finding's line (found BY SPAN, not by
///   position: M7, `--version 1.0.0 oci://…` edits the version first), and
///   `o[span] == old`; plus at most one more: exactly the
///   [`version_comment`] range after that span (M4b-2, an updated pinned
///   ref), or the target's `--version` span (M7, an updated chart);
/// - finding ↦ target is injective (no target is replaced twice);
/// - every insertion sits at the end of the finding's line, starts with
///   `"  # "` and has no `\n`;
/// - all of this is checked BEFORE `apply` (its `debug_assert` panics on
///   overlapping replacements, so an overlap must be an `Err` here);
/// - finally `apply(o, coalesce_comments(edits ordered by (line,
///   replacement start)))` equals `e1`: the combined comment is in byte
///   order whatever the scan order.
pub fn check_spans(o: &str, e1: &str, findings: &[Finding]) -> Result<(), String> {
    let targets = discover(o).expect("fixture parses");
    let lines = LineIndex::new(o);
    let mut claimed: Vec<Option<usize>> = vec![None; targets.len()];
    let mut ordered: Vec<(usize, usize, &Finding)> = Vec::new();
    for (i, f) in findings.iter().enumerate() {
        if f.edits.is_empty() {
            continue;
        }
        let at = format!("line {}", f.line + 1);
        let reps: Vec<&Splice> = f.edits.iter().filter(|s| s.start != s.end).collect();
        let target_of = |r: &Splice| {
            targets
                .iter()
                .position(|t| t.line() == f.line && t.start() == r.start && t.end() == r.end)
        };
        let Some((ri, ti)) = reps
            .iter()
            .enumerate()
            .find_map(|(ri, r)| Some((ri, target_of(r)?)))
        else {
            return Err(format!(
                "{at}: replacement {} is not the span of a discovered target on this line",
                reps.iter()
                    .map(|r| format!("{}..{}", r.start, r.end))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        };
        let r = reps[ri];
        let others: Vec<&Splice> = reps
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != ri)
            .map(|(_, s)| *s)
            .collect();
        let version_span = match &targets[ti] {
            PinTarget::HelmOci {
                version:
                    Some(HelmVersion {
                        span: Some((s, e)), ..
                    }),
                ..
            } => Some(*s..*e),
            _ => None,
        };
        match others[..] {
            [] => {}
            [c] if version_comment(o, &lines, f.line, r.end) == Some(c.start..c.end) => {}
            [c] if version_span == Some(c.start..c.end) => {}
            [c] => {
                return Err(format!(
                    "{at}: second replacement {}..{} is neither the version comment item nor the `--version` span",
                    c.start, c.end
                ));
            }
            _ => {
                return Err(format!(
                    "{at}: {} replacements, expected exactly one",
                    reps.len()
                ));
            }
        }
        if let Some(prev) = claimed[ti].replace(i) {
            return Err(format!(
                "{at}: target {}..{} is replaced by two findings (#{prev} and #{i})",
                r.start, r.end
            ));
        }
        if o.get(r.start..r.end) != Some(f.old.as_str()) {
            return Err(format!(
                "{at}: replaced bytes {:?} differ from the finding's old {:?}",
                o.get(r.start..r.end),
                f.old
            ));
        }
        for s in f.edits.iter().filter(|s| s.start == s.end) {
            if lines.line_end(f.line) != Some(s.start) {
                return Err(format!(
                    "{at}: insertion at {} is not at the line end {:?}",
                    s.start,
                    lines.line_end(f.line)
                ));
            }
            if !s.text.starts_with("  # ") || s.text.contains('\n') {
                return Err(format!(
                    "{at}: insertion {:?} is not a one-line comment",
                    s.text
                ));
            }
        }
        ordered.push((f.line, r.start, f));
    }
    ordered.sort_by_key(|&(line, start, _)| (line, start));
    let edits: Vec<Splice> = ordered
        .iter()
        .flat_map(|(_, _, f)| f.edits.iter().cloned())
        .collect();
    let got = apply(o, &coalesce_comments(edits));
    if got != e1 {
        return Err(format!(
            "the file differs from the original with every replacement and the combined comments applied in byte order:\nexpected {got:?}\nactual   {e1:?}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod swap_tests {
    use super::*;

    fn row(line: usize, status: Status, old: &str, new: &str, reason: &str) -> Row {
        Row {
            plugin: "gitlab-ci",
            kind: pin_gitlab_ci::HELM_OCI,
            file: "x.yml".to_string(),
            line,
            reference: String::new(),
            old: old.to_string(),
            new: Some(new.to_string()),
            status,
            reason: Some(reason.to_string().into()),
            reason_class: None,
            var: None,
            notice: Default::default(),
            follow_up: None,
        }
    }

    /// N6 (M7 final review): the chart is edited on line 1 and its
    /// `--version` token on line 2, which does not continue line 1's
    /// command: the swap is not accepted, so the file must not pass. (The
    /// continuation form is the fixture's literal block, §G.8 line 17.)
    #[test]
    fn version_swap_only_on_the_rows_line() {
        let o = "helm pull oci://h/c@sha256:0\n  --version 1.0.0\n";
        let e = "helm pull oci://h/c@sha256:1\n  --version 1.2.0\n";
        let rows = [row(
            1,
            Status::Updated,
            "oci://h/c@sha256:0",
            "oci://h/c@sha256:1",
            "--version 1.0.0 -> 1.2.0",
        )];
        assert!(check_lines(o, e, &rows).is_err());
    }

    /// M8b: a `pinned` row rewrites `--version` only for a range.
    #[test]
    fn version_swap_of_a_pinned_row_needs_a_range() {
        let o = "helm pull oci://h/c --version ~1.2\n";
        let e = "helm pull oci://h/c@sha256:1 --version 1.2.0\n";
        let pinned = |reason| {
            let new = "oci://h/c@sha256:1";
            [row(1, Status::Pinned, "oci://h/c", new, reason)]
        };
        let range = pinned("--version ~1.2 -> 1.2.0");
        assert_eq!(check_lines(o, e, &range).map(|_| ()), Ok(()));
        let o = o.replace("~1.2", "1.0.0");
        assert!(check_lines(&o, e, &pinned("--version 1.0.0 -> 1.2.0")).is_err());
    }
}
