//! The `Helm` plugin through `DynPlugin::plan` against a fake registry
//! (T12 H2 strings and skips; T14 H3 maps).

mod common;

use std::path::Path;

use common::*;
use pin_core::edit::{Splice, apply};
use pin_core::plugin::{KindSet, Plugin, RefPatterns, Selection};
use pin_core::report::Status;
use pin_helm::values::ValuesTarget;
use pin_helm::{Helm, VALUES_IMAGE};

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
    assert!(matches!(targets[2], ValuesTarget::Map(_)));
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
