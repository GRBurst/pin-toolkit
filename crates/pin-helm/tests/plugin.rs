//! The `Helm` plugin through `DynPlugin::plan` against a fake registry
//! (T12 H2 strings and skips; T14 H3 maps).

mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use pin_core::edit::{Splice, apply};
use pin_core::plugin::{KindSet, Plugin, RefPatterns, Selection};
use pin_core::policy::{BaseSettings, Policy, Rule, Settings, Style, Trust, What};
use pin_core::report::{ReasonClass, Status};
use pin_helm::values::ValuesTarget;
use pin_helm::{Helm, HelmTarget, VALUES_IMAGE};

const NO_TAG: &str = "no tag; the chart may supply it";

/// The text with every finding's edits applied.
fn edited(text: &str, findings: &[pin_core::plugin::Finding]) -> String {
    let edits: Vec<Splice> = findings.iter().flat_map(|f| f.edits.clone()).collect();
    apply(text, &edits)
}

fn ignoring(patterns: &[&str]) -> Selection {
    Selection {
        ignore: RefPatterns::new(patterns.iter().map(|p| p.to_string())),
        ..selection()
    }
}

/// S1–S3: an image string pins like a C1 image; the quotes stay.
#[tokio::test]
async fn string_pins_like_c1() {
    let reg = Registry::start().await;
    let text = "image: nginx:1.25\nb:\n  image: \"nginx:1.25\"\nsidecarImage: 'ghcr.io/o/a:v1'\n";
    let found = reg.plan(text, &selection()).await;
    let (n, a) = (digest_of("library/nginx", "1.25"), digest_of("o/a", "v1"));
    let new: Vec<_> = found.iter().map(|f| f.new.clone().unwrap()).collect();
    assert_eq!(
        new,
        [
            format!("nginx:1.25@{n}"),
            format!("\"nginx:1.25@{n}\""),
            format!("'ghcr.io/o/a:v1@{a}'"),
        ]
    );
    for f in &found {
        assert_eq!((f.status, f.kind), (Status::Pinned, VALUES_IMAGE), "{f:?}");
        assert_eq!(f.edits.len(), 1);
    }
    assert_eq!(found.iter().map(|f| f.line).collect::<Vec<_>>(), [0, 2, 3]);
    assert_eq!(
        edited(text, &found),
        format!(
            "image: nginx:1.25@{n}\nb:\n  image: \"nginx:1.25@{n}\"\nsidecarImage: 'ghcr.io/o/a:v1@{a}'\n"
        )
    );
}

/// S4: a current digest is `ok` and untouched.
#[tokio::test]
async fn string_current_is_ok() {
    let reg = Registry::start().await;
    let text = format!("image: nginx:1.25@{}\n", digest_of("library/nginx", "1.25"));
    let found = reg.plan(&text, &selection()).await;
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].status, found[0].edits.len()), (Status::Ok, 0));
    assert_eq!(edited(&text, &found), text);
}

/// S6: `--update` bumps the tag and pins the new digest.
#[tokio::test]
async fn string_update() {
    let reg = Registry::start().await;
    let text = "image: nginx:1.25.3\n";
    let found = reg.plan_update(text, &selection()).await;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].status, Status::Updated, "{:?}", found[0].reason);
    let want = format!("nginx:1.27.0@{}", digest_of("library/nginx", "1.27.0"));
    assert_eq!(found[0].new.as_deref(), Some(want.as_str()));
    assert_eq!(edited(text, &found), format!("image: {want}\n"));
}

/// P-no-request: skip rows (§D) never reach the registry and keep their
/// reason texts.
#[tokio::test]
async fn skips_send_no_request() {
    let reg = Registry::start().await;
    let digest_only = format!("image: nginx@sha256:{}\n", "a".repeat(64));
    let text = format!(
        "a:\n  image: nginx\nb:\n  image: \"nginx\"\nc:\n  {}\
         d:\n  image: \"{{{{ .Values.r }}}}/nginx:1.25\"\ne:\n  image: {{{{ .Values.image }}}}\n\
         f:\n  image: |\n    nginx:1.25\ng:\n  image: \"nginx:\n    1.25\"\n\
         h:\n  image: \"Not A Ref\"\n\
         i:\n  image:\n    image: ingress-nginx/controller\n    tag: \"v1.15.1\"\n\
         j:\n  image:\n    repository: nginx\n\
         k:\n  image:\n    repository: nginx\n    tag: \"{{{{ .Chart.AppVersion }}}}\"\n\
         l:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    imageDigest: x\n",
        digest_only
    );
    let found = reg.plan(&text, &selection()).await;
    let rows: Vec<_> = found
        .iter()
        .map(|f| (f.status, f.reason.as_deref().unwrap_or("")))
        .collect();
    let skipped = |r| (Status::Skipped, r);
    assert_eq!(
        rows,
        [
            skipped(NO_TAG),
            skipped(NO_TAG),
            skipped(NO_TAG),
            skipped("templated"),
            skipped("templated"),
            skipped("block scalar"),
            skipped("multi-line scalar"),
            skipped("unparseable reference"),
            skipped("image map without repository key"),
            skipped(NO_TAG),
            skipped("templated"),
            skipped("unsupported digest key: imageDigest"),
        ]
    );
    assert!(found.iter().all(|f| f.edits.is_empty() && f.new.is_none()));
    assert_eq!(reg.requests().await, 0);
}

/// T20 review M3: a double-quoted image string with a `\` escape is not
/// edited: a moved digest behind `\u0040` made the re-pin panic, an update
/// behind `\x3a` wrote a corrupt reference. No request is sent.
#[tokio::test]
async fn escaped_strings_are_skipped() {
    let reg = Registry::start().await;
    let stale = format!("sha256:{}", "0".repeat(64));
    let repin = format!("image: \"nginx:1.25.3\\u0040{stale}\"\n");
    let update = "image: \"nginx\\x3a1.25.3\"\n";
    let found = [
        reg.plan(&repin, &selection()).await,
        reg.plan_update(update, &selection()).await,
    ];
    for f in found.iter().flatten() {
        assert_eq!(f.status, Status::Skipped, "{f:?}");
        assert_eq!(f.reason.as_deref(), Some("escaped characters"));
        assert!(f.edits.is_empty() && f.new.is_none(), "{f:?}");
    }
    assert_eq!(found.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(reg.requests().await, 0);
}

/// T20 review L2: under a non-empty `global.imageRegistry` a map without its
/// own registry is skipped without a request; a map with one is pinned.
#[tokio::test]
async fn global_registry_skips_maps_without_registry() {
    let reg = Registry::start().await;
    let text = "global:\n  imageRegistry: mirror.example\na:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n";
    let found = reg.plan(text, &selection()).await;
    let rows: Vec<_> = found
        .iter()
        .map(|f| (f.status, f.reason.as_deref()))
        .collect();
    assert_eq!(rows, [(Status::Skipped, Some("global.imageRegistry set"))]);
    assert_eq!(reg.requests().await, 0);
}

/// `values-image` off: nothing is scanned, so nothing is planned.
#[tokio::test]
async fn kind_off_scans_nothing() {
    let reg = Registry::start().await;
    let mut kinds = KindSet::defaults(&pin_helm::KINDS);
    kinds.set(VALUES_IMAGE, false);
    let sel = Selection::from(kinds);
    let text = "image: nginx:1.25\nm:\n  image:\n    repository: nginx\n    tag: \"1\"\n";
    assert!(reg.plan(text, &sel).await.is_empty());
    assert_eq!(reg.requests().await, 0);
}

/// `ignore` matches the reference of a string and the composed reference of
/// a map (§F.9); an ignored target is never resolved.
#[tokio::test]
async fn ignore_matches_reference() {
    let reg = Registry::start().await;
    let text = "image: nginx:1.25\nother:\n  image: alpine:3.20\nm:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n";
    let lines = async |patterns: &[&str]| {
        let found = reg.plan(text, &ignoring(patterns)).await;
        found.iter().map(|f| f.line).collect::<Vec<_>>()
    };
    assert_eq!(lines(&["nginx:*"]).await, [2]);
    assert_eq!(lines(&["alpine:*"]).await, [0, 5]);
    // the key of each target form
    let targets = Helm
        .scan(
            Path::new("values.yaml"),
            text,
            &KindSet::defaults(&pin_helm::KINDS),
        )
        .unwrap();
    let keys: Vec<_> = targets
        .iter()
        .map(|t| Helm.ignore_key(t).unwrap())
        .collect();
    assert_eq!(keys, ["nginx:1.25", "alpine:3.20", "nginx:1.25"]);
    assert!(matches!(
        targets[2],
        HelmTarget::Values(ValuesTarget::Map(_))
    ));
}

/// D143: the selection's `tag_digest` reaches the scan.
#[tokio::test]
async fn tag_digest_reaches_scan() {
    let reg = Registry::start().await;
    let text = "image:\n  repository: nginx\n  tag: \"1.25\"\n";
    let off = Selection {
        tag_digest: false,
        ..selection()
    };
    let found = reg.plan(text, &off).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].status, Status::Skipped);
    assert_eq!(found[0].reason.as_deref(), Some("no digest key"));
    assert_eq!(reg.requests().await, 0);
    let on = reg.plan(text, &selection()).await;
    assert_ne!(on[0].reason.as_deref(), Some("no digest key"));
}

/// D154: a skipped row is keyed by its reference (the decoded value, the
/// composed parts), not by the token as written.
#[tokio::test]
async fn skips_honour_ignore() {
    let reg = Registry::start().await;
    let text = "image: \"nginx\"\nm:\n  image: {repository: x/y, tag: \"\"}\n";
    let found = reg.plan(text, &selection()).await;
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].reference, "nginx");
    assert_eq!(found[0].old, "\"nginx\"");
    assert_eq!(found[0].reason.as_deref(), Some(NO_TAG));
    assert_eq!(found[1].reference, "x/y");
    assert!(
        reg.plan(text, &ignoring(&["nginx", "x/y"]))
            .await
            .is_empty()
    );
    let only_map = reg.plan(text, &ignoring(&["x/y"])).await;
    assert_eq!(only_map.len(), 1);
    assert_eq!(only_map[0].reference, "nginx");
    assert_eq!(reg.requests().await, 0);
}

// ---- T14: image maps (H3) ----

use pin_core::moved::short_id;
use pin_core::oci::RegistryClient;
use pin_core::plugin::Finding;
use pin_core::run::UpdatePolicy;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The hex of the fake digest of `{repo}:{tag}` (what a `sha:` key holds).
fn hex(repo: &str, tag: &str) -> String {
    hex_of(repo, tag)
}

/// `{repository: nginx, tag}` under `image:`, plus `extra` lines.
fn nginx(tag: &str, extra: &str) -> String {
    format!("image:\n  repository: nginx\n  tag: {tag}\n{extra}")
}

fn only(found: Vec<Finding>) -> Finding {
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

/// M1–M3: no digest key → the digest joins the tag, quoted; the row sits on
/// the repository line.
#[tokio::test]
async fn map_tag_digest_pins() {
    let reg = Registry::start().await;
    let text = "image:\n  repository: nginx\n  tag: \"1.25\"\na:\n  image:\n    repository: nginx\n    tag: 1.20\nb:\n  image:\n    repository: nginx\n    tag: '1.25'\n";
    let found = reg.plan(text, &selection()).await;
    let (d25, d20) = (
        digest_of("library/nginx", "1.25"),
        digest_of("library/nginx", "1.20"),
    );
    let rows: Vec<_> = found
        .iter()
        .map(|f| (f.status, f.line, f.old.as_str(), f.new.clone().unwrap()))
        .collect();
    assert_eq!(
        rows,
        [
            (Status::Pinned, 1, "nginx:1.25", format!("nginx:1.25@{d25}")),
            (Status::Pinned, 5, "nginx:1.20", format!("nginx:1.20@{d20}")),
            (Status::Pinned, 9, "nginx:1.25", format!("nginx:1.25@{d25}")),
        ]
    );
    assert!(
        found
            .iter()
            .all(|f| f.reference == f.old && f.kind == VALUES_IMAGE)
    );
    assert_eq!(
        edited(text, &found),
        format!(
            "image:\n  repository: nginx\n  tag: \"1.25@{d25}\"\na:\n  image:\n    repository: nginx\n    tag: \"1.20@{d20}\"\nb:\n  image:\n    repository: nginx\n    tag: '1.25@{d25}'\n"
        )
    );
}

/// M4–M6: an existing `digest:` key is filled and the tag kept: a quoted
/// token keeps its quotes, a block null gets an insertion, `~` is replaced.
#[tokio::test]
async fn map_digest_key_fills() {
    let reg = Registry::start().await;
    let d = digest_of("library/nginx", "1.25");
    let text = "a:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    digest: \"\"\nb:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    digest: # c\nc:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    digest: ~\n";
    let found = reg.plan(text, &selection()).await;
    assert_eq!(
        found.iter().map(|f| f.status).collect::<Vec<_>>(),
        [Status::Pinned; 3]
    );
    assert!(
        found
            .iter()
            .all(|f| f.new.as_deref() == Some(&format!("nginx:1.25@{d}")))
    );
    assert_eq!(found.iter().map(|f| f.line).collect::<Vec<_>>(), [2, 7, 12]);
    assert_eq!(
        found.iter().map(|f| f.edits.len()).collect::<Vec<_>>(),
        [1, 1, 1]
    );
    assert_eq!(
        edited(text, &found),
        format!(
            "a:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    digest: \"{d}\"\nb:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    digest: {d} # c\nc:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    digest: {d}\n"
        )
    );
}

/// M7, M18: a current digest (key or tag form) is `ok`.
#[tokio::test]
async fn map_current_is_ok() {
    let reg = Registry::start().await;
    let d = digest_of("library/nginx", "1.25");
    let text = format!(
        "a:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    digest: {d}\nb:\n  image:\n    repository: nginx\n    tag: \"1.25@{d}\"\n"
    );
    let found = reg.plan(&text, &selection()).await;
    assert_eq!(found.len(), 2);
    for f in &found {
        assert_eq!(
            (f.status, f.edits.len(), f.new.clone()),
            (Status::Ok, 0, None),
            "{f:?}"
        );
        assert_eq!(f.reference, format!("nginx:1.25@{d}"));
    }
    // the tag-digest option never blocks the check of an existing tag digest
    let off = Selection {
        tag_digest: false,
        ..selection()
    };
    let again = reg.plan(&text, &off).await;
    assert_eq!(
        again.iter().map(|f| f.status).collect::<Vec<_>>(),
        [Status::Ok; 2]
    );
}

/// M4b-3: a pinned exact tag whose digest moved is re-pinned with the
/// image-exact warning, in the digest key and in the tag.
#[tokio::test]
async fn map_moved_digest_repins_with_notice() {
    let reg = Registry::start().await;
    let (stale, now) = (
        format!("sha256:{}", "0".repeat(64)),
        digest_of("library/nginx", "1.25.3"),
    );
    let text = format!(
        "a:\n  image:\n    repository: nginx\n    tag: \"1.25.3\"\n    digest: {stale}\nb:\n  image:\n    repository: nginx\n    tag: \"1.25.3@{stale}\"\n"
    );
    let found = reg.plan(&text, &selection()).await;
    let reason = format!(
        "tag moved: 1.25.3 was {}, now {}; re-pinned (moved-tags.image-exact = warn)",
        short_id(&stale),
        short_id(&now)
    );
    for f in &found {
        assert_eq!(f.status, Status::Pinned, "{f:?}");
        assert_eq!(f.reason.as_deref(), Some(reason.as_str()));
        assert_eq!(f.notice, pin_core::report::Notice::Warn);
    }
    assert_eq!(
        edited(&text, &found),
        format!(
            "a:\n  image:\n    repository: nginx\n    tag: \"1.25.3\"\n    digest: {now}\nb:\n  image:\n    repository: nginx\n    tag: \"1.25.3@{now}\"\n"
        )
    );
}

/// Final review L4: a re-pin whose map edit is refused is `unresolved
/// (internal: unsafe edit)` without the moved-tag notice (as
/// `pin_inline_image` and `run::unresolve`): the warning belongs to a
/// re-pin that happened. The map is made unsafe by hand (a tag outside the
/// D148 grammar); `discover` never builds one.
#[tokio::test]
async fn refused_repin_drops_the_notice() {
    let reg = Registry::start().await;
    let stale = format!("sha256:{}", "0".repeat(64));
    let text = format!("image:\n  repository: nginx\n  tag: \"1.25.3@{stale}\"\n");
    let mut targets = Helm
        .scan(Path::new("values.yaml"), &text, &selection().kinds)
        .unwrap();
    let Some(HelmTarget::Values(ValuesTarget::Map(m))) = targets.first_mut() else {
        panic!("{targets:?}")
    };
    m.tag.value = format!("1.25.3 x@{stale}");
    let src = pin_core::plugin::Source::new(Path::new("values.yaml"), &text);
    let f = Helm
        .resolve(&reg.ctx(UpdatePolicy::for_tests()), &src, &targets[0])
        .await;
    assert_eq!(
        (f.status, f.reason.as_deref(), f.edits.len()),
        (Status::Unresolved, Some("internal: unsafe edit"), 0),
        "{f:?}"
    );
    assert_eq!(f.notice, pin_core::report::Notice::Plain, "{f:?}");
}

/// M19: `--update` writes the new tag with its digest, in the digest-key
/// form (two edits: tag and key) and in the tag form (one edit).
#[tokio::test]
async fn map_update_both_forms() {
    let reg = Registry::start().await;
    let d = digest_of("library/nginx", "1.27.0");
    let text = "a:\n  image:\n    repository: nginx\n    tag: 1.25.3\n    digest: \"\"\nb:\n  image:\n    repository: nginx\n    tag: \"1.25.3\"\n";
    let found = reg.plan_update(text, &selection()).await;
    assert_eq!(
        found.iter().map(|f| f.status).collect::<Vec<_>>(),
        [Status::Updated; 2]
    );
    assert_eq!(
        found.iter().map(|f| f.edits.len()).collect::<Vec<_>>(),
        [2, 1]
    );
    assert!(found.iter().all(|f| f.old == "nginx:1.25.3"));
    assert!(
        found
            .iter()
            .all(|f| f.new.as_deref() == Some(&format!("nginx:1.27.0@{d}")))
    );
    assert_eq!(
        edited(text, &found),
        format!(
            "a:\n  image:\n    repository: nginx\n    tag: \"1.27.0\"\n    digest: \"{d}\"\nb:\n  image:\n    repository: nginx\n    tag: \"1.27.0@{d}\"\n"
        )
    );
}

/// D146, M16a–c: the kube-prometheus-stack shape. An empty `sha` is filled
/// in bare hex and the tag stays; the hex is checked like a digest; `--update`
/// writes tag and hex, never an `@` in the tag.
#[tokio::test]
async fn map_sha_fills_and_checks() {
    let reg = Registry::start().await;
    let repo = "prometheus/alertmanager";
    let (d, h) = (digest_of(repo, "v0.28.1"), hex(repo, "v0.28.1"));
    let sha = |v: &str| {
        format!(
            "alertmanager:\n  image:\n    registry: quay.io\n    repository: {repo}\n    tag: v0.28.1\n    sha: {v}\n"
        )
    };
    // M16a: empty -> filled, tag bytes unchanged
    let text = sha("\"\"");
    let f = only(reg.plan(&text, &selection()).await);
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(
        f.new.as_deref(),
        Some(format!("quay.io/{repo}:v0.28.1@{d}").as_str())
    );
    assert_eq!(edited(&text, &[f]), sha(&format!("\"{h}\"")));
    // M16b: a block null with a comment
    let text = "a:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    sha: # c\n";
    let f = only(reg.plan(text, &selection()).await);
    assert_eq!(
        edited(text, &[f]),
        format!(
            "a:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n    sha: \"{}\" # c\n",
            hex("library/nginx", "1.25")
        )
    );
    // M16c: current -> ok; stale -> re-pinned with the moved-tag reason, hex replaced
    let current = sha(&h);
    let f = only(reg.plan(&current, &selection()).await);
    assert_eq!((f.status, f.edits.len()), (Status::Ok, 0), "{f:?}");
    let stale_hex = "0".repeat(64);
    let stale = sha(&stale_hex);
    let f = only(reg.plan(&stale, &selection()).await);
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert!(
        f.reason
            .as_deref()
            .is_some_and(|r| r.starts_with("tag moved: v0.28.1 was"))
    );
    assert_eq!(edited(&stale, &[f]), sha(&format!("\"{h}\"")));
    // --update: tag and sha move, no `@` in the tag
    let f = only(reg.plan_update(&text_sha_update(repo), &selection()).await);
    assert_eq!(f.status, Status::Updated, "{:?}", f.reason);
    let (d2, h2) = (digest_of(repo, "v0.29.0"), hex(repo, "v0.29.0"));
    assert_eq!(
        f.new.as_deref(),
        Some(format!("quay.io/{repo}:v0.29.0@{d2}").as_str())
    );
    assert_eq!(
        edited(&text_sha_update(repo), &[f]),
        format!(
            "alertmanager:\n  image:\n    registry: quay.io\n    repository: {repo}\n    tag: \"v0.29.0\"\n    sha: \"{h2}\"\n"
        )
    );
}

fn text_sha_update(repo: &str) -> String {
    format!(
        "alertmanager:\n  image:\n    registry: quay.io\n    repository: {repo}\n    tag: v0.28.1\n    sha: \"\"\n"
    )
}

/// The Docker Hub tag listing answering `tag_last_pushed` per tag.
fn hub_mock(repo: &str, entries: &[(&str, &str)]) -> Mock {
    let results: Vec<_> = entries
        .iter()
        .map(|(name, ts)| serde_json::json!({ "name": name, "tag_last_pushed": ts }))
        .collect();
    Mock::given(method("GET"))
        .and(path(format!("/v2/repositories/{repo}/tags")))
        .and(query_param("page_size", "100"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({ "count": results.len(), "next": null, "results": results }),
        ))
}

/// M30: the release-age guard holds back a young tag for a map as for an
/// image string; the file is untouched.
#[tokio::test]
async fn map_release_age_skip() {
    let reg = Registry::start().await;
    let hub = MockServer::start().await;
    hub_mock(
        "library/nginx",
        &[
            ("1.25.3", "2020-01-01T00:00:00Z"),
            ("1.27.0", "2999-01-01T00:00:00Z"),
        ],
    )
    .mount(&hub)
    .await;
    let update = UpdatePolicy {
        enabled: true,
        min_age_days: 14,
        ..UpdatePolicy::for_tests()
    };
    let client: RegistryClient = reg.client().with_hub_base(&hub.uri());
    let ctx = reg.ctx_with(update, client);
    let text = "image:\n  repository: nginx\n  tag: \"1.25.3\"\n";
    let f = only(reg.plan_with(&ctx, text, &selection()).await);
    assert_eq!(f.status, Status::Skipped, "{:?}", f.reason);
    assert_eq!(f.reason.as_deref(), Some("release age: no candidate ≥ 14d"));
    assert!(f.edits.is_empty());
}

/// M30: a registry failure reaches the row as `unresolved`.
#[tokio::test]
async fn map_unresolved_passes_reason() {
    let reg = Registry::start().await;
    let f = only(
        reg.plan(
            &nginx("\"1\"", "").replace("nginx", "missing-app"),
            &selection(),
        )
        .await,
    );
    assert_eq!(f.status, Status::Unresolved);
    assert!(
        f.reason.as_deref().is_some_and(|r| r.contains("not found")),
        "{:?}",
        f.reason
    );
    assert!(f.edits.is_empty() && f.new.is_none());
}

/// P-edits: every map finding has at most two edits, disjoint, and an empty
/// splice only as the insertion after a `digest:`/`sha:` colon.
#[tokio::test]
async fn map_findings_have_at_most_two_edits() {
    let reg = Registry::start().await;
    let d = digest_of("library/nginx", "1.25");
    let mut text = String::new();
    for (i, extra) in [
        "".to_string(),
        "  digest:\n".to_string(),
        "  digest: ~\n".to_string(),
        "  digest: \"\"\n".to_string(),
        "  sha:\n".to_string(),
        "  sha: ''\n".to_string(),
        format!("  digest: {d}\n"),
        "  digest: sha256:00\n".to_string(),
    ]
    .iter()
    .enumerate()
    {
        text.push_str(&format!(
            "m{i}:\n  image:\n    repository: nginx\n    tag: 1.25.3\n"
        ));
        for l in extra.lines() {
            text.push_str(&format!("  {l}\n"));
        }
        text.push_str(&format!(
            "s{i}: {{image: {{repository: nginx, tag: \"1.25\"}}}}\n"
        ));
    }
    for found in [
        reg.plan(&text, &selection()).await,
        reg.plan_update(&text, &selection()).await,
    ] {
        assert!(found.len() >= 16);
        for f in &found {
            assert!(f.edits.len() <= 2, "{f:?}");
            let mut sorted = f.edits.clone();
            sorted.sort_by_key(|e| (e.start, e.end));
            for w in sorted.windows(2) {
                assert!(w[0].end <= w[1].start, "{f:?}");
            }
            for e in &sorted {
                assert!(e.start != e.end || text[..e.start].ends_with(':'), "{f:?}");
            }
        }
        // each edit is applied against the original text without overlap
        let _ = edited(&text, &found);
    }
}

/// T8 (§D.2 H1–H6): every values row names its class: a templated image
/// and an unparseable map reference are policy, an off rule is off.
#[tokio::test]
async fn values_reason_classes() {
    let reg = Registry::start().await;
    let text = "a:\n  image: \"{{ .Values.r }}/nginx:1.25\"\n\
                b:\n  image:\n    repository: \"Not A Ref\"\n    tag: \"1.0\"\n";
    let found = reg.plan(text, &selection()).await;
    let got: Vec<_> = found.iter().map(|f| (f.status, f.reason_class)).collect();
    assert_eq!(
        got,
        [
            (Status::Skipped, Some(ReasonClass::Policy)),
            (Status::Skipped, Some(ReasonClass::Policy)),
        ],
        "{found:?}"
    );

    let rule = Rule {
        what: Some(What::parse("helm:values-image").unwrap()),
        where_: None,
        whose: None,
        set: Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        },
        key: (0, 1, 1, 0),
        label: "pin.rules[0] in repo".into(),
    };
    let base = BaseSettings {
        style: Style::Digest,
        update: UpdatePolicy::for_tests(),
    };
    let ctx = reg.ctx(UpdatePolicy::for_tests()).with_policy(Policy::new(
        base,
        vec![rule],
        Arc::new(Trust::default()),
    ));
    let found = reg
        .plan_with(&ctx, "image: nginx:1.25\n", &selection())
        .await;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].reason_class, Some(ReasonClass::Off), "{found:?}");
}
