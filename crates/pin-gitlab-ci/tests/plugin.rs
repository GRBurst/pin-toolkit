//! `GitlabCi` plugin contract (M5c C9): pure kind-filtered scan, identity,
//! host gate before any client, include policy through `Ctx`.

mod common;

use std::path::Path;

use common::*;
use pin_core::edit::Splice;
use pin_core::moved::{MoveAction, MovedPolicy, MovedSpec, RuleSpec, short_id};
use pin_core::oci::{ChartRef, ImageRef, RegistryClient};
use pin_core::plugin::{
    DynPlugin, ImagePaths, KindSet, Plugin, PluginMeta, RefPatterns, ScanError, Selection, Source,
};
use pin_core::report::{Notice, Status};
use pin_core::run::{
    AgePolicy, Ctx, FileError, GitlabEnv, ResolverEnv, RunOptions, Undated, UpdatePolicy, pin_file,
};
use pin_core::ver::docker::pick_latest_stable;
use pin_gitlab_ci::discover::PinTarget;
use pin_gitlab_ci::{GitlabCi, KINDS};

fn env() -> ResolverEnv {
    ResolverEnv::default()
}

#[test]
fn scan_filters_by_kind() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/ci-rich.yml"
    ))
    .unwrap();
    let p = GitlabCi;
    let path = Path::new("ci-rich.yml");

    let on = KindSet::defaults(&KINDS);
    assert_eq!(p.scan(path, &text, &on).unwrap().len(), 7);

    let mut no_include = KindSet::defaults(&KINDS);
    no_include.set("include", false);
    let targets = p.scan(path, &text, &no_include).unwrap();
    assert_eq!(targets.len(), 6);
    assert!(
        !targets
            .iter()
            .any(|t| matches!(t, PinTarget::IncludeRef { .. }))
    );

    let mut no_image = KindSet::defaults(&KINDS);
    no_image.set("image", false);
    assert_eq!(p.scan(path, &text, &no_image).unwrap().len(), 5);
}

/// D16, T29: `service` off drops the `services:` targets (no rows); the
/// `image:` targets stay.
#[test]
fn service_kind_off_drops_service_rows() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/ci-rich.yml"
    ))
    .unwrap();
    let p = GitlabCi;
    let mut no_service = KindSet::defaults(&KINDS);
    no_service.set("service", false);
    let targets = p
        .scan(Path::new("ci-rich.yml"), &text, &no_service)
        .unwrap();
    let images: Vec<(usize, &str)> = targets
        .iter()
        .filter_map(|t| match t {
            PinTarget::Image { kind, .. } => Some((t.line(), *kind)),
            _ => None,
        })
        .collect();
    assert_eq!(images, [(2, "image"), (7, "image")]);
    assert_eq!(targets.len(), 3, "two images and the include");
}

#[test]
fn ids_kinds_and_files() {
    // `Plugin`, `DynPlugin` and `PluginMeta` all in scope: plain method
    // calls resolve to the one `PluginMeta` method set (P22).
    fn as_dyn(p: &dyn DynPlugin) -> &'static str {
        p.id()
    }
    let p = GitlabCi;
    assert_eq!(p.id(), "gitlab-ci");
    assert_eq!(as_dyn(&p), "gitlab-ci");
    assert_eq!(
        p.kinds().iter().map(|k| k.id).collect::<Vec<_>>(),
        ["image", "service", "component", "include", "helm-oci"]
    );
    let ctx = Ctx::new(
        pin_core::run::UpdatePolicy::for_tests(),
        0,
        ResolverEnv::default(),
    );
    assert!(ctx.gitlab_enabled("gitlab.com") && !ctx.gitlab_enabled("gitlab.example.com"));
}

/// Review L9: the component host gate reads the one `GitlabEnv` (primary ∪
/// `hosts`); a host outside it is skipped without a request.
#[tokio::test]
async fn component_host_enabled_by_env() {
    let fakes = start_fakes().await;
    let mut env = ResolverEnv {
        gitlab: GitlabEnv {
            primary: "gitlab.com".into(),
            hosts: ["gitlab.example.com".to_string()].into(),
            ..Default::default()
        },
        ..Default::default()
    };
    env.base_urls
        .gitlab
        .insert("gitlab.example.com".into(), fakes.gitlab.uri());
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env);
    let p = GitlabCi;
    let resolve = async |text: &str| {
        let targets = p
            .scan(Path::new("x.yml"), text, &KindSet::defaults(&KINDS))
            .unwrap();
        assert_eq!(targets.len(), 1);
        p.resolve(&ctx, &Source::new(Path::new("x.yml"), text), &targets[0])
            .await
    };

    let f = resolve("component: gitlab.example.com/g/p/c@main\n").await;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    let seen = fakes.gitlab.received_requests().await.unwrap().len();
    assert!(seen > 0);

    let f = resolve("component: other.example/g/p/c@main\n").await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason.as_deref(), Some("host not enabled: other.example"));
    assert_eq!(fakes.gitlab.received_requests().await.unwrap().len(), seen);
}

#[tokio::test]
async fn component_other_host_builds_no_client() {
    let p = GitlabCi;
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
    let text = "component: example.org/g/p/c@1.0.0\n";
    let targets = p
        .scan(Path::new("x.yml"), text, &KindSet::defaults(&KINDS))
        .unwrap();
    assert_eq!(targets.len(), 1);
    let f = p
        .resolve(&ctx, &Source::new(Path::new("x.yml"), text), &targets[0])
        .await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason.as_deref(), Some("host not enabled: example.org"));
    assert_eq!(f.kind, "component");
    assert!(f.edits.is_empty());
    assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
}

/// Scan `text` (one target expected) and resolve it on `ctx`.
async fn resolve_one(ctx: &Ctx, text: &str) -> pin_core::plugin::Finding {
    let p = GitlabCi;
    let targets = p
        .scan(Path::new("x.yml"), text, &KindSet::defaults(&KINDS))
        .unwrap();
    assert_eq!(targets.len(), 1, "{text:?}");
    p.resolve(ctx, &Source::new(Path::new("x.yml"), text), &targets[0])
        .await
}

/// G1 (C3b, D73): a `$`-host component, in either form, is `skipped
/// (templated host)`: no client, no request, no host mapping.
#[tokio::test]
async fn include_component_templated_host_skipped() {
    for host in ["$CI_SERVER_FQDN", "$CI_SERVER_HOST", "${CI_SERVER_FQDN}"] {
        let text = format!("include:\n  - component: {host}/g/p/c@1.0.0\n");
        let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
        let f = resolve_one(&ctx, &text).await;
        assert_eq!(f.status, Status::Skipped, "{text:?}");
        assert_eq!(f.reason.as_deref(), Some("templated host"), "{text:?}");
        assert_eq!(f.kind, "component");
        assert!(f.edits.is_empty());
        assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
    }
}

/// G1: the root form gets the same reason (C3b is "same as C3").
#[tokio::test]
async fn root_component_templated_host_skipped() {
    for host in ["$CI_SERVER_FQDN", "$CI_SERVER_HOST", "${CI_SERVER_FQDN}"] {
        let text = format!("component: {host}/g/p/c@1.0.0\n");
        let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
        let f = resolve_one(&ctx, &text).await;
        assert_eq!(f.status, Status::Skipped, "{text:?}");
        assert_eq!(f.reason.as_deref(), Some("templated host"), "{text:?}");
        assert!(f.edits.is_empty());
        assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
    }
}

/// Guard (green at RED): a parseable-looking reference without a version,
/// and a `$` outside the host, stay `unparseable reference`.
#[tokio::test]
async fn component_unparseable_reason_unchanged() {
    for value in ["gitlab.com/g/p/c", "gitlab.com/$G/c"] {
        for text in [
            format!("component: {value}\n"),
            format!("include:\n  - component: {value}\n"),
        ] {
            let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
            let f = resolve_one(&ctx, &text).await;
            assert_eq!(f.status, Status::Skipped, "{text:?}");
            assert_eq!(
                f.reason.as_deref(),
                Some("unparseable reference"),
                "{text:?}"
            );
        }
    }
}

#[tokio::test]
async fn include_pin_has_replacement_and_comment() {
    let fakes = start_fakes().await;
    let p = GitlabCi;
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
        .with_gitlab("gitlab.com", Ok(gitlab_client(&fakes)));
    let text = "include:\n  project: g/p\n  ref: main\n";
    let targets = p
        .scan(Path::new("x.yml"), text, &KindSet::defaults(&KINDS))
        .unwrap();
    assert_eq!(targets.len(), 1);
    let f = p
        .resolve(&ctx, &Source::new(Path::new("x.yml"), text), &targets[0])
        .await;
    let sha = fake_hex("g%2Fp@main", 40);
    let start = text.find("main").unwrap();
    let line_end = text.len() - 1;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(f.kind, "include");
    assert_eq!(f.new.as_deref(), Some(sha.as_str()));
    assert_eq!(
        f.edits,
        [
            Splice::replace(start, start + 4, sha.clone()),
            Splice::insert(line_end, "  # main"),
        ]
    );
}

/// Review H1: tab separators after `key:` do not change what is pinned; the
/// edits index the original text.
#[tokio::test]
async fn include_pin_with_tab_separators() {
    let fakes = start_fakes().await;
    let p = GitlabCi;
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
        .with_gitlab("gitlab.com", Ok(gitlab_client(&fakes)));
    let text = "include:\n  project:\tg/p\n  ref:\tmain\n";
    let targets = p
        .scan(Path::new("x.yml"), text, &KindSet::defaults(&KINDS))
        .unwrap();
    assert_eq!(targets.len(), 1);
    let f = p
        .resolve(&ctx, &Source::new(Path::new("x.yml"), text), &targets[0])
        .await;
    let sha = fake_hex("g%2Fp@main", 40);
    let start = text.find("main").unwrap();
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(
        f.edits,
        [
            Splice::replace(start, start + 4, sha),
            Splice::insert(text.len() - 1, "  # main"),
        ]
    );
}

/// Review M2: a trailing comment must not land inside a multi-line sibling
/// scalar of a flow include; that include is `skipped (no safe place for
/// comment)` and untouched, the rest of the file is still pinned, and the
/// result still parses.
#[tokio::test]
async fn include_without_a_safe_comment_place_is_skipped() {
    let fakes = start_fakes().await;
    let dir = std::path::PathBuf::from(format!(".tmp/plugin-nocomment-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, nl) in [("lf.yml", "\n"), ("crlf.yml", "\r\n")] {
        let path = dir.join(name);
        let text = [
            "include:",
            "  - {project: g/p, ref: main, file: a",
            "      .yml}",
            "  - {project: g/r, ref: dev, file: \"b\\",
            "      .yml\"}",
            "  - project: g/q",
            "    ref: dev",
            "",
        ]
        .join(nl);
        std::fs::write(&path, &text).unwrap();
        let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
            .with_gitlab("gitlab.com", Ok(gitlab_client(&fakes)));
        let opts = RunOptions {
            dry_run: false,
            check: false,
            concurrency: 4,
        };
        let rows = pin_file(
            &GitlabCi,
            &ctx,
            &path,
            &path.display().to_string(),
            &KindSet::defaults(&KINDS).into(),
            &opts,
        )
        .await
        .unwrap();
        let got: Vec<(usize, Status, Option<&str>)> = rows
            .iter()
            .map(|r| (r.line, r.status, r.reason.as_deref()))
            .collect();
        let no_place = Some("no safe place for comment");
        assert_eq!(
            got,
            [
                (2, Status::Skipped, no_place),
                (4, Status::Skipped, no_place),
                (7, Status::Pinned, None),
            ],
            "{name}"
        );
        let out = std::fs::read_to_string(&path).unwrap();
        let sha = fake_hex("g%2Fq@dev", 40);
        // only the safe include changed: its ref and its comment
        let want = text.replace("ref: dev\n", &format!("ref: {sha}  # dev\n"));
        let want = want.replace("ref: dev\r\n", &format!("ref: {sha}  # dev\r\n"));
        assert_eq!(out, want, "{name}");
        // the pinned file still parses
        assert!(pin_gitlab_ci::discover::discover(&out).is_ok(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A reference at a target path that cannot be spliced (block scalar) is
/// reported `skipped (<reason>)`; no resolver is built and nothing is edited.
#[tokio::test]
async fn unsupported_target_is_skipped_without_client() {
    let p = GitlabCi;
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
    let text = "image: >-\n  alpine:3.20\n";
    let t = PinTarget::Unsupported {
        kind: "image",
        line: 1,
        start: 12,
        end: 23,
        value: "alpine:3.20".into(),
        reason: "block scalar",
    };
    let f = p
        .resolve(&ctx, &Source::new(Path::new("x.yml"), text), &t)
        .await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason.as_deref(), Some("block scalar"));
    assert_eq!(f.kind, "image");
    assert_eq!(f.old, "alpine:3.20");
    assert_eq!(f.line, 1);
    assert!(f.edits.is_empty());
    assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
}

/// §6.9: a file that is not valid YAML is a scan error with the parser's
/// line (1-based) — no partial targets, no fallback to line scanning.
#[test]
fn scan_invalid_yaml_is_scan_error() {
    let p = GitlabCi;
    let on = KindSet::defaults(&KINDS);
    assert_eq!(
        p.scan(Path::new("x.yml"), "a: 1\nb: c: d\n", &on),
        Err(ScanError {
            line: Some(2),
            msg: "invalid YAML: mapping values are not allowed in this context".into()
        })
    );
    let err = p
        .scan(Path::new("x.yml"), "job:\n\timage: alpine:3.20\n", &on)
        .unwrap_err();
    assert_eq!(err.line, Some(2));
    assert!(err.msg.starts_with("invalid YAML: "), "{}", err.msg);
}

/// Review L1: bare-CR line endings are a scan error, not a mangled scan.
#[test]
fn scan_bare_cr_is_scan_error() {
    let p = GitlabCi;
    let on = KindSet::defaults(&KINDS);
    assert_eq!(
        p.scan(Path::new("x.yml"), "image: alpine:3.20\rjob: x\r", &on),
        Err(ScanError {
            line: Some(1),
            msg: "bare CR line endings are not supported".into()
        })
    );
}

/// A parse error becomes `FileError::Parse` with path and line; nothing is
/// written and no resolver is built.
#[tokio::test]
async fn invalid_yaml_file_is_parse_error_and_untouched() {
    let dir = std::path::PathBuf::from(format!(".tmp/plugin-badyaml-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ci.yml");
    let text = "image: alpine:3.20\nb: c: d\n";
    std::fs::write(&path, text).unwrap();

    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
    let opts = RunOptions {
        dry_run: false,
        check: false,
        concurrency: 4,
    };
    let err = pin_file(
        &GitlabCi,
        &ctx,
        &path,
        &path.display().to_string(),
        &KindSet::defaults(&KINDS).into(),
        &opts,
    )
    .await
    .unwrap_err();
    assert_eq!(
        err,
        FileError::Parse {
            path: path.display().to_string(),
            line: Some(2),
            msg: "invalid YAML: mapping values are not allowed in this context".into()
        }
    );
    assert!(
        err.to_string()
            .ends_with(":2: invalid YAML: mapping values are not allowed in this context"),
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// §7.1 `ignore` (T-D17): image keys are the unquoted value, include keys
/// `{project}@{ref}`; ignored targets have no finding, the others are
/// unchanged (P-ignore).
#[tokio::test]
async fn gitlab_ci_ignore_keys() {
    let fakes = start_fakes().await;
    let text = "\
image: \"registry.example.com/legacy/x:1\"
job:
  image: alpine:3.20
  services:
    - registry.example.com/current/y:2
include:
  - project: g/p
    ref: main
  - project: g/q
    ref: main
";
    let hosts = ["docker.io", "registry.example.com"];
    let reg = RegistryClient::new(
        Default::default(),
        hosts
            .iter()
            .map(|h| (h.to_string(), fakes.registry.uri()))
            .collect(),
    );
    let ctx = || {
        Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
            .with_oci(Ok(reg.clone()))
            .with_gitlab("gitlab.com", Ok(gitlab_client(&fakes)))
    };
    let path = Path::new("x.yml");
    let kinds = KindSet::defaults(&KINDS);
    let all = GitlabCi
        .plan(&ctx(), path, text, &kinds.clone().into(), 4)
        .await
        .unwrap();
    assert_eq!(all.len(), 5);
    let sel = Selection {
        kinds,
        ignore: RefPatterns::new([
            "registry.example.com/legacy/*".to_string(),
            "g/p@main".to_string(),
        ]),
        image_paths: ImagePaths::default(),
        tag_digest: true,
        strict: true,
        aliases: Default::default(),
    };
    let kept = GitlabCi.plan(&ctx(), path, text, &sel, 4).await.unwrap();
    let want: Vec<_> = all
        .into_iter()
        .filter(|f| f.reference != "registry.example.com/legacy/x:1" && f.line != 7)
        .collect();
    assert_eq!(want.len(), 3);
    assert_eq!(kept, want);
}

/// M2: a Selection with `image-paths` plans the listed values through
/// `scan_selected`; built-in kinds and an empty set keep their behaviour.
async fn plan_selected(
    fakes: &common::Fakes,
    text: &str,
    sel: &Selection,
) -> Vec<pin_core::plugin::Finding> {
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
        .with_oci(Ok(registry_client(fakes)))
        .with_gitlab("gitlab.com", Ok(gitlab_client(fakes)));
    GitlabCi
        .plan(&ctx, Path::new("x.yml"), text, sel, 4)
        .await
        .unwrap()
}

const SPEC_DOC: &str =
    "spec:\n  inputs:\n    image:\n      default: alpine:3.20\n---\njob:\n  image: alpine:3.20\n";

fn spec_sel(kinds: KindSet) -> Selection {
    Selection {
        kinds,
        ignore: RefPatterns::default(),
        image_paths: ImagePaths::parse_all(["spec.inputs.image.default"]).unwrap(),
        tag_digest: true,
        strict: true,
        aliases: Default::default(),
    }
}

#[tokio::test]
async fn scan_selected_pins_component_default() {
    let fakes = start_fakes().await;
    let rows = plan_selected(&fakes, SPEC_DOC, &spec_sel(KindSet::defaults(&KINDS))).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    let digest = format!("@sha256:{}", fake_hex("library/alpine:3.20", 64));
    let spec = rows.iter().find(|f| f.line == 3).expect("spec default row");
    assert_eq!(spec.kind, "image");
    assert_eq!(spec.status, Status::Pinned, "{:?}", spec.reason);
    assert!(
        spec.new.as_deref().is_some_and(|n| n.ends_with(&digest)),
        "{:?}",
        spec.new
    );
    let job = rows.iter().find(|f| f.line == 6).expect("job row");
    assert_eq!(job.status, Status::Pinned, "{:?}", job.reason);
}

#[tokio::test]
async fn image_paths_respect_kind_off() {
    let fakes = start_fakes().await;
    let mut kinds = KindSet::defaults(&KINDS);
    kinds.set("image", false);
    let rows = plan_selected(&fakes, SPEC_DOC, &spec_sel(kinds)).await;
    assert!(rows.is_empty(), "{rows:?}");
}

#[tokio::test]
async fn image_paths_keep_service_kind_off() {
    let fakes = start_fakes().await;
    let text = "job:\n  services: [postgres:16]\n";
    let sel = |on: bool| {
        let mut kinds = KindSet::defaults(&KINDS);
        kinds.set("service", on);
        Selection {
            kinds,
            ignore: RefPatterns::default(),
            image_paths: ImagePaths::parse_all(["*.services.*"]).unwrap(),
            tag_digest: true,
            strict: true,
            aliases: Default::default(),
        }
    };
    let off = plan_selected(&fakes, text, &sel(false)).await;
    assert!(off.is_empty(), "{off:?}");
    let on = plan_selected(&fakes, text, &sel(true)).await;
    assert_eq!(on.len(), 1, "{on:?}");
    assert_eq!(on[0].kind, "service");
}

/// Guard: an empty `image-paths` set adds no targets to a spec-style header.
#[tokio::test]
async fn no_image_paths_no_new_targets() {
    let fakes = start_fakes().await;
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let rows = plan_selected(&fakes, SPEC_DOC, &sel).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].line, 6);
}

// ---- G1 (C3b): include components resolve like the root `component:` -----

/// Table V (Design notes §E.3): every value class the component policy sees.
const COMPONENT_VALUES: [&str; 10] = [
    "gitlab.com/g/p/c@1.0.0",
    "gitlab.com/g/p/c@main",
    "gitlab.com/g/p/c@~latest",
    "gitlab.com/g/p/c@1.0",
    "gitlab.com/g/p/c@e3262fdd0914fa823210cdb79a8c421e2cef79d8",
    "other.example.com/g/p/c@1.0.0",
    "$CI_SERVER_FQDN/g/p/c@1.0.0",
    "$CI_SERVER_HOST/g/p/c@1.0.0",
    "gitlab.com/g/missing/c@1.0.0",
    "gitlab.com/g/p/c",
];

fn component_ctx(fakes: &common::Fakes) -> Ctx {
    Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
        .with_gitlab("gitlab.com", Ok(gitlab_client(fakes)))
}

/// G1 property P-equiv (guard, green at RED): for every value of V, the
/// include form and the root form have equal (kind, status, reason, new)
/// and the same comment text; the include edits stay on the component line
/// and leave the `inputs:` bytes unchanged.
#[tokio::test]
async fn include_component_resolves_like_root_component() {
    let fakes = start_fakes().await;
    for v in COMPONENT_VALUES {
        let include = format!("include:\n  - component: {v}\n    inputs:\n      stage: build\n");
        let root = format!("component: {v}\n");
        let fi = resolve_one(&component_ctx(&fakes), &include).await;
        let fr = resolve_one(&component_ctx(&fakes), &root).await;
        let key = |f: &pin_core::plugin::Finding| {
            let comment: Vec<&Splice> = f.edits.iter().filter(|e| e.start == e.end).collect();
            (
                f.kind,
                f.status,
                f.reason.clone(),
                f.new.clone(),
                comment.iter().map(|e| e.text.clone()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(key(&fi), key(&fr), "{v}");
        assert_eq!(fi.kind, "component", "{v}");

        // every include edit lies inside the component line (line 1)
        let line_start = include.find("  - component").unwrap();
        let line_end = include.find("\n    inputs").unwrap();
        for e in &fi.edits {
            assert!(
                line_start <= e.start && e.end <= line_end,
                "{v}: {e:?} outside the component line"
            );
        }
        let edited = pin_core::edit::apply(&include, &fi.edits);
        assert!(
            edited.ends_with("    inputs:\n      stage: build\n"),
            "{v}: {edited:?}"
        );
    }
}

/// G1 review M1: a literal host with a `$` in the project, name or version
/// is `skipped (templated reference)` in both forms, like `include: ref: $X`:
/// no request is sent (it would 404 and turn a green `--check` red).
#[tokio::test]
async fn component_templated_reference_skipped() {
    let fakes = start_fakes().await;
    for value in [
        "gitlab.com/g/p/c@$CI_COMMIT_SHA",
        "gitlab.com/g/p/c@${VERSION}",
        "gitlab.com/g/p/c@$[[ inputs.version ]]",
        "gitlab.com/$GROUP/p/c@1.0.0",
        "gitlab.com/g/p/$NAME@1.0.0",
    ] {
        for text in [
            format!("component: {value}\n"),
            format!("include:\n  - component: {value}\n"),
        ] {
            let before = fakes.gitlab.received_requests().await.unwrap().len();
            let f = resolve_one(&component_ctx(&fakes), &text).await;
            assert_eq!(f.status, Status::Skipped, "{text:?}");
            assert_eq!(f.reason.as_deref(), Some("templated reference"), "{text:?}");
            assert!(f.edits.is_empty(), "{text:?}");
            let after = fakes.gitlab.received_requests().await.unwrap().len();
            assert_eq!(before, after, "{text:?}: request sent");
        }
    }
}

/// G1 (C3b): a block include item pins like the root form: the token span
/// is replaced and `  # 1.0.0` is inserted at the line end.
#[tokio::test]
async fn include_component_pin_has_replacement_and_comment() {
    let fakes = start_fakes().await;
    let text = "include:\n  - component: gitlab.com/g/p/c@1.0.0\n";
    let f = resolve_one(&component_ctx(&fakes), text).await;
    let sha = fake_hex("g%2Fp@1.0.0", 40);
    let start = text.find("gitlab.com").unwrap();
    let end = start + "gitlab.com/g/p/c@1.0.0".len();
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(
        f.edits,
        [
            Splice::replace(start, end, format!("gitlab.com/g/p/c@{sha}")),
            Splice::insert(text.len() - 1, "  # 1.0.0"),
        ]
    );
}

/// G1 (R6): `component` off drops the include component; a sibling
/// `project`/`ref` item stays an include target.
#[tokio::test]
async fn include_component_kind_off() {
    let p = GitlabCi;
    let text = "include:\n  - project: g/p\n    ref: main\n  - component: gitlab.com/g/p/c@1.0.0\n";
    let mut off = KindSet::defaults(&KINDS);
    off.set("component", false);
    let targets = p.scan(Path::new("x.yml"), text, &off).unwrap();
    assert_eq!(targets.len(), 1, "{targets:?}");
    assert!(matches!(&targets[0], PinTarget::IncludeRef { value, .. } if value == "main"));
}

/// G1 (T-D17): the `ignore` key of a quoted include component is the value
/// with quotes stripped, as for the root form.
#[test]
fn include_component_ignore_key() {
    let p = GitlabCi;
    let text = "include:\n  - component: \"gitlab.com/g/p/c@1.0.0\"\n";
    let targets = p
        .scan(Path::new("x.yml"), text, &KindSet::defaults(&KINDS))
        .unwrap();
    assert_eq!(
        p.ignore_key(&targets[0]).as_deref(),
        Some("gitlab.com/g/p/c@1.0.0")
    );
}

/// G1 host gate (D45 path): a host outside the enabled set builds no client.
#[tokio::test]
async fn include_component_other_host_builds_no_client() {
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
    let f = resolve_one(&ctx, "include:\n  - component: other.example/g/p/c@1.0.0\n").await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason.as_deref(), Some("host not enabled: other.example"));
    assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
}

/// M4b-2 (G1 review M2): a line that already has a comment gets the version
/// appended at its end (`…  # keep this note  # 1.0.0`), before a CRLF.
#[tokio::test]
async fn pin_appends_version_after_existing_comment() {
    let fakes = start_fakes().await;
    let c_sha = fake_hex("g%2Fp@1.0.0", 40);
    let i_sha = fake_hex("g%2Fp@main", 40);
    let c_tok = "gitlab.com/g/p/c@1.0.0";
    for (text, token, new, comment) in [
        (
            "component: gitlab.com/g/p/c@1.0.0  # keep this note\n",
            c_tok,
            format!("gitlab.com/g/p/c@{c_sha}"),
            "  # 1.0.0",
        ),
        (
            "include:\n  project: g/p\n  ref: main  # keep\n",
            "main",
            i_sha.clone(),
            "  # main",
        ),
        (
            "include: { project: g/p, ref: main }  # flow\n",
            "main",
            i_sha.clone(),
            "  # main",
        ),
        (
            "component: gitlab.com/g/p/c@1.0.0  # keep this note\r\n",
            c_tok,
            format!("gitlab.com/g/p/c@{c_sha}"),
            "  # 1.0.0",
        ),
    ] {
        let f = resolve_one(&component_ctx(&fakes), text).await;
        let start = text.find(token).unwrap();
        let line_end = text.trim_end_matches(['\r', '\n']).len();
        assert_eq!(f.status, Status::Pinned, "{text:?}: {:?}", f.reason);
        assert_eq!(
            f.edits,
            [
                Splice::replace(start, start + token.len(), new),
                Splice::insert(line_end, comment),
            ],
            "{text:?}"
        );
    }
}

// ── M4b-2 T8: comment-aware re-pin (D14 verify) ─────────────────────

/// A commit SHA no fake ever answers (the "moved tag" stand-in).
const SHA0: &str = "e3262fdd0914fa823210cdb79a8c421e2cef79d8";

/// S(p, r): the commit the fake GitLab answers for project `p` (URL-encoded)
/// and ref `r`.
fn s(p: &str, r: &str) -> String {
    fake_hex(&format!("{p}@{r}"), 40)
}

async fn requests(fakes: &common::Fakes) -> usize {
    fakes.gitlab.received_requests().await.unwrap().len()
}

/// Scan `text` and resolve every target on `ctx`.
async fn resolve_all(ctx: &Ctx, text: &str) -> Vec<pin_core::plugin::Finding> {
    let p = GitlabCi;
    let src = Source::new(Path::new("x.yml"), text);
    let mut out = Vec::new();
    for t in p
        .scan(Path::new("x.yml"), text, &KindSet::defaults(&KINDS))
        .unwrap()
    {
        out.push(p.resolve(ctx, &src, &t).await);
    }
    out
}

/// A pinned component whose version comment resolves to its SHA is `ok`
/// after one resolve request; nothing is edited.
#[tokio::test]
async fn repin_component_matching_comment_is_ok() {
    let fakes = start_fakes().await;
    let text = format!(
        "component: gitlab.com/g/p/c@{}  # 1.0.0\n",
        s("g%2Fp", "1.0.0")
    );
    let before = requests(&fakes).await;
    let f = resolve_one(&component_ctx(&fakes), &text).await;
    assert_eq!(f.status, Status::Ok, "{:?}", f.reason);
    assert!(f.edits.is_empty());
    assert_eq!(f.new, None);
    assert_eq!(
        requests(&fakes).await,
        before + 1,
        "the comment is re-resolved"
    );
}

/// D14, M4b-3 (owner Q1/round 3, D80): the exact tag named by the comment
/// moved → blocked by default: `unresolved`, nothing is edited.
#[tokio::test]
async fn repin_component_moved_exact_tag_is_blocked() {
    let fakes = start_fakes().await;
    let text = format!("component: gitlab.com/g/p/c@{SHA0}  # 1.0.0\n");
    let f = resolve_one(&component_ctx(&fakes), &text).await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert!(f.edits.is_empty());
    assert_eq!(f.new, None);
}

/// An include pinned to a branch head re-pins to the branch's commit.
#[tokio::test]
async fn repin_include_branch_comment() {
    let fakes = start_fakes().await;
    let text = format!("include:\n  project: g/p\n  ref: {SHA0}  # main\n");
    let f = resolve_one(&component_ctx(&fakes), &text).await;
    let start = text.find(SHA0).unwrap();
    let sha = s("g%2Fp", "main");
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(sha.as_str()));
    assert_eq!(f.edits, [Splice::replace(start, start + 40, sha)]);
}

/// A flow single include: the version comment after `}` is read. `v1.2.3`
/// is exact (blocked by default, M4b-3), so the re-pin is accepted.
#[tokio::test]
async fn repin_include_flow_comment() {
    let fakes = start_fakes().await;
    let text = format!("include: {{ project: g/p, ref: {SHA0} }}  # v1.2.3\n");
    let ctx = component_ctx(&fakes).with_moved(moved(MovedSpec {
        accept: true,
        ..MovedSpec::for_tests()
    }));
    let f = resolve_one(&ctx, &text).await;
    let start = text.find(SHA0).unwrap();
    let sha = s("g%2Fp", "v1.2.3");
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(f.edits, [Splice::replace(start, start + 40, sha)]);
    assert!(
        f.reason
            .as_deref()
            .unwrap()
            .ends_with("; re-pinned (--accept-moved)"),
        "{:?}",
        f.reason
    );
}

// ── M4b-3 T6: moved-tag guard on the pin path (D80, D81) ────────────

fn moved(spec: MovedSpec) -> MovedPolicy {
    MovedPolicy::compile(spec).unwrap()
}

fn rule(pattern: &str, action: MoveAction) -> RuleSpec {
    RuleSpec {
        pattern: pattern.to_string(),
        action,
    }
}

/// `tag moved: {v} was e3262fdd0914, now {S(p, v)}`.
fn moved_head(p: &str, v: &str) -> String {
    format!(
        "tag moved: {v} was {}, now {}",
        short_id(SHA0),
        short_id(&s(p, v))
    )
}

/// Owner round 3: a moved exact git tag blocks by default (component and
/// include): `unresolved` with the block text, nothing written.
#[tokio::test]
async fn default_git_exact_blocks() {
    let fakes = start_fakes().await;
    for (text, v) in [
        (
            format!("component: gitlab.com/g/p/c@{SHA0}  # 1.0.0\n"),
            "1.0.0",
        ),
        (
            format!("include:\n  project: g/p\n  ref: {SHA0}  # v1.2.3\n"),
            "v1.2.3",
        ),
    ] {
        let f = resolve_one(&component_ctx(&fakes), &text).await;
        assert_eq!(f.status, Status::Unresolved, "{text:?}");
        assert_eq!(
            f.reason.as_deref().map(str::to_string),
            Some(format!(
                "{} — possible supply-chain attack; verify it, then re-run with --accept-moved",
                moved_head("g%2Fp", v)
            )),
            "{text:?}"
        );
        assert!(f.edits.is_empty(), "{text:?}");
        assert_eq!(f.new, None, "{text:?}");
    }
}

/// A moved branch (floating) re-pins quietly: today's token edit, the
/// reason for JSON, notice quiet.
#[tokio::test]
async fn default_git_floating_is_quiet() {
    let fakes = start_fakes().await;
    let include = format!("include:\n  project: g/p\n  ref: {SHA0}  # main\n");
    let component = format!("component: gitlab.com/g/p/c@{SHA0}  # main\n");
    let sha = s("g%2Fp", "main");
    for (text, new) in [
        (&include, sha.clone()),
        (&component, format!("gitlab.com/g/p/c@{sha}")),
    ] {
        let f = resolve_one(&component_ctx(&fakes), text).await;
        let start = if text.starts_with("component") {
            text.find("gitlab.com").unwrap()
        } else {
            text.find(SHA0).unwrap()
        };
        let end = text.find("  #").unwrap();
        assert_eq!(f.status, Status::Pinned, "{text:?}: {:?}", f.reason);
        assert_eq!(
            f.edits,
            [Splice::replace(start, end, new.clone())],
            "{text:?}"
        );
        assert_eq!(f.new.as_deref(), Some(new.as_str()), "{text:?}");
        assert_eq!(f.notice, Notice::Quiet, "{text:?}");
        assert_eq!(
            f.reason.as_deref().map(str::to_string),
            Some(format!(
                "{}; re-pinned (moved-tags.floating = quiet)",
                moved_head("g%2Fp", "main")
            )),
            "{text:?}"
        );
    }
}

/// A git major tag (`v1`, < 3 numeric parts) is floating: quiet re-pin.
#[tokio::test]
async fn git_floating_version_tag_is_quiet() {
    let fakes = start_fakes().await;
    let text = format!("include:\n  project: g/p\n  ref: {SHA0}  # v1\n");
    let f = resolve_one(&component_ctx(&fakes), &text).await;
    let start = text.find(SHA0).unwrap();
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(
        f.edits,
        [Splice::replace(start, start + 40, s("g%2Fp", "v1"))]
    );
    assert_eq!(f.notice, Notice::Quiet);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{}; re-pinned (moved-tags.floating = quiet)",
            moved_head("g%2Fp", "v1")
        ))
    );
}

/// D99 (review L3): a rule matches the component's host lowercased, so
/// spelling the host `GitLab.com` in the file cannot bypass a stricter
/// rule (here `block` over the `floating = quiet` class setting).
#[tokio::test]
async fn git_rule_matches_the_host_lowercased() {
    let fakes = start_fakes().await;
    let text = format!("component: GitLab.com/g/p/c@{SHA0}  # main\n");
    let ctx = component_ctx(&fakes).with_moved(moved(MovedSpec {
        rules: vec![rule(r"^gitlab\.com/g/p/", MoveAction::Block)],
        ..MovedSpec::for_tests()
    }));
    let f = resolve_one(&ctx, &text).await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert!(f.edits.is_empty());
    assert_eq!(f.new, None);
}

/// Rules match the full reference (`{primary}/{project}@{version}` for an
/// include, `{host}/{project}/{name}@{version}` for a component);
/// `--accept-moved` turns the component's block into a warning.
#[tokio::test]
async fn git_rule_and_accept() {
    let fakes = start_fakes().await;
    let include = format!("include:\n  project: g/p\n  ref: {SHA0}  # v1.2.3\n");
    let component = format!("component: gitlab.com/g/p/c@{SHA0}  # 1.0.0\n");
    let rules = component_ctx(&fakes).with_moved(moved(MovedSpec {
        rules: vec![
            rule(r"^gitlab\.com/g/p@", MoveAction::Warn),
            rule(r"^gitlab\.com/g/p/c@1\.0\.0$", MoveAction::Quiet),
        ],
        ..MovedSpec::for_tests()
    }));
    let f = resolve_one(&rules, &include).await;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(f.notice, Notice::Warn);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{}; re-pinned (moved-tags.rules[0])",
            moved_head("g%2Fp", "v1.2.3")
        ))
    );
    let f = resolve_one(&rules, &component).await;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(f.notice, Notice::Quiet);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{}; re-pinned (moved-tags.rules[1])",
            moved_head("g%2Fp", "1.0.0")
        ))
    );
    let accept = component_ctx(&fakes).with_moved(moved(MovedSpec {
        accept: true,
        ..MovedSpec::for_tests()
    }));
    let f = resolve_one(&accept, &component).await;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(f.notice, Notice::Warn);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{}; re-pinned (--accept-moved)",
            moved_head("g%2Fp", "1.0.0")
        ))
    );
}

/// P-no-request: a SHA whose line has no usable version comment is `ok`
/// and sends no request (as before M4b-2).
#[tokio::test]
async fn sha_without_usable_comment_is_ok_without_request() {
    let fakes = start_fakes().await;
    let c = |comment: &str| format!("component: gitlab.com/g/p/c@{SHA0}{comment}\n");
    let texts = [
        c(""),
        c("  # keep this note"),
        c("  # main, dev"),
        c("  # ~latest"),
        c("  # $V"),
        c(&format!("  # {SHA0}")),
        format!("include:\n  project: g/p\n  ref: {SHA0}\n"),
        format!(
            "include: [{{project: g/a, ref: {SHA0}}}, {{project: g/b, ref: {SHA0}}}]  # main, dev\n"
        ),
        format!(
            "include: [{{project: g/a, ref: {SHA0}}}, {{project: g/b, ref: {SHA0}}}]  # main\n"
        ),
        // comment_ok = false: the line break lies inside a quoted sibling
        format!("include: {{project: g/p, ref: {SHA0}, file: \"a  # main\n  .yml\"}}\n"),
    ];
    for text in &texts {
        let before = requests(&fakes).await;
        let fs = resolve_all(&component_ctx(&fakes), text).await;
        assert!(!fs.is_empty(), "{text:?}");
        for f in &fs {
            assert_eq!(f.status, Status::Ok, "{text:?}: {:?}", f.reason);
            assert!(f.edits.is_empty(), "{text:?}");
        }
        assert_eq!(requests(&fakes).await, before, "{text:?}: request sent");
    }
}

/// The comment names a ref that does not exist → the client's text.
#[tokio::test]
async fn repin_comment_not_found_is_unresolved() {
    let fakes = start_fakes().await;
    let text = format!("component: gitlab.com/g/missing/c@{SHA0}  # 1.0.0\n");
    let f = resolve_one(&component_ctx(&fakes), &text).await;
    assert_eq!(f.status, Status::Unresolved);
    assert_eq!(
        f.reason.as_deref(),
        Some(
            "g/missing:1.0.0 not found (no tag or branch) — the comment \"# 1.0.0\" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line"
        )
    );
    assert!(f.edits.is_empty());
}

/// The gates come first: a disabled host or a `$` host builds no client.
#[tokio::test]
async fn repin_keeps_gates() {
    for (text, reason) in [
        (
            format!("component: other.example/g/p/c@{SHA0}  # 1.0.0\n"),
            "host not enabled: other.example",
        ),
        (
            format!("component: $CI_SERVER_FQDN/g/p/c@{SHA0}  # 1.0.0\n"),
            "templated host",
        ),
    ] {
        let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env());
        let f = resolve_one(&ctx, &text).await;
        assert_eq!(f.status, Status::Skipped, "{text:?}");
        assert_eq!(f.reason.as_deref(), Some(reason), "{text:?}");
        assert_eq!(ctx.resolvers_built(), Vec::<&str>::new());
    }
}

/// M4b-2 T9: the fake tag list pages with `x-next-page` (250 tags in three
/// requests of 100) and agrees with the single-tag endpoint on every id.
#[tokio::test]
async fn fake_tag_list_pages_and_ids() {
    let fakes = start_fakes().await;
    let ctx = component_ctx(&fakes);
    let before = requests(&fakes).await;
    let many = ctx.gitlab_tags(None, "g/many").await.unwrap();
    assert_eq!(many.len(), 250);
    assert_eq!(requests(&fakes).await - before, 3);
    let names: Vec<&str> = many.iter().map(|t| t.name.as_str()).collect();
    let want: Vec<String> = common::fake_tag_list("g%2Fmany")
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(names, want);
    let tags = ctx.gitlab_tags(None, "g/p").await.unwrap();
    assert_eq!(tags.len(), common::fake_tag_list("g%2Fp").len());
    for t in &tags {
        let sha = ctx.gitlab_resolve(None, "g/p", &t.name).await.unwrap();
        assert_eq!(t.commit, sha, "{}", t.name);
    }
}

/// M4b-3 T15: the fake release lists date by the later of `created_at` and
/// `released_at` (§G.5), other projects have none, `g/brokenrel` fails, and
/// every tag's `committed_unix` is its fake commit date.
#[tokio::test]
async fn fake_releases_and_commit_dates() {
    let fakes = start_fakes().await;
    let ctx = component_ctx(&fakes);
    let date = |s: &str| pin_core::ver::age::parse_rfc3339_unix(s).unwrap();
    for p in ["g/rel", "g/backdated", "g/p"] {
        let enc = p.replace('/', "%2F");
        let want: std::collections::BTreeMap<String, i64> = common::fake_releases(&enc)
            .into_iter()
            .map(|(t, c, r)| (t.to_string(), date(c.unwrap()).max(date(r.unwrap()))))
            .collect();
        assert_eq!(ctx.gitlab_releases(None, p).await.unwrap(), want, "{p}");
    }
    let rel = ctx.gitlab_releases(None, "g/rel").await.unwrap();
    assert_eq!(rel.get("1.1.0"), Some(&date(common::TAG_OLD)));
    assert_eq!(rel.get("1.2.0"), Some(&date(common::TAG_YOUNG)));
    assert_eq!(
        ctx.gitlab_releases(None, "g/brokenrel").await.unwrap_err(),
        "gitlab api: 500 Internal Server Error"
    );
    for p in ["g/rel", "g/p"] {
        let enc = p.replace('/', "%2F");
        for t in ctx.gitlab_tags(None, p).await.unwrap() {
            let want = date(common::fake_commit_date(&enc, &t.name));
            assert_eq!(t.committed_unix, Some(want), "{p} {}", t.name);
        }
    }
}

/// A Ctx with `--update` (and `--update-major` iff `allow_major`) on the
/// fake GitLab as `gitlab.com`.
fn update_ctx(fakes: &common::Fakes, allow_major: bool) -> Ctx {
    let update = UpdatePolicy {
        enabled: true,
        allow_major,
        ..UpdatePolicy::for_tests()
    };
    Ctx::new(update, pin_core::run::now_unix(), env())
        .with_gitlab("gitlab.com", Ok(gitlab_client(fakes)))
}

/// The paths the fake GitLab received, in order.
async fn request_paths(fakes: &common::Fakes) -> Vec<String> {
    let reqs = fakes.gitlab.received_requests().await.unwrap();
    reqs.iter().map(|r| r.url.path().to_string()).collect()
}

/// The version `--update` should pick for `cur` over the fake list of `p`
/// (URL-encoded), computed with pin-core's image rule (P-update-consistent).
fn picked(p: &str, cur: &str, allow_major: bool) -> Option<String> {
    let names: Vec<String> = common::fake_tag_list(p)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    pick_latest_stable(cur, &names, allow_major).filter(|v| v != cur)
}

/// M4b-2 T10: an unpinned component is bumped to the picked tag's SHA (from
/// the list, no second resolve) with the picked version as its comment.
#[tokio::test]
async fn update_component_unpinned() {
    let fakes = start_fakes().await;
    let text = "component: gitlab.com/g/p/c@1.0.0\n";
    let f = resolve_one(&update_ctx(&fakes, false), text).await;
    let v = picked("g%2Fp", "1.0.0", false).unwrap();
    assert_eq!(v, "1.2.0", "§G.4");
    let new = format!("gitlab.com/g/p/c@{}", s("g%2Fp", &v));
    let end = text.len() - 1;
    assert_eq!(f.status, Status::Updated, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(new.as_str()));
    assert_eq!(
        f.edits,
        [
            Splice::replace(11, end, new),
            Splice::insert(end, format!("  # {v}"))
        ]
    );
    assert_eq!(
        request_paths(&fakes).await,
        [
            "/projects/g%2Fp/repository/tags/1.0.0",
            "/projects/g%2Fp/repository/tags"
        ]
    );
}

/// A pinned component with a version comment is bumped: the token and the
/// comment item are replaced, nothing is appended.
#[tokio::test]
async fn update_component_pinned_rewrites_comment_item() {
    let fakes = start_fakes().await;
    let text = format!(
        "component: gitlab.com/g/p/c@{}  # 1.0.0\n",
        s("g%2Fp", "1.0.0")
    );
    let f = resolve_one(&update_ctx(&fakes, false), &text).await;
    let v = picked("g%2Fp", "1.0.0", false).unwrap();
    let new = format!("gitlab.com/g/p/c@{}", s("g%2Fp", &v));
    let token_end = text.find("  #").unwrap();
    let c = text.rfind("1.0.0").unwrap();
    assert_eq!(f.status, Status::Updated, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(new.as_str()));
    assert_eq!(
        f.edits,
        [
            Splice::replace(11, token_end, new),
            Splice::replace(c, c + 5, v)
        ]
    );
}

/// Includes (primary host) are bumped like components, unpinned and pinned.
#[tokio::test]
async fn update_include_unpinned_and_pinned() {
    let fakes = start_fakes().await;
    let ctx = update_ctx(&fakes, false);
    let v = picked("g%2Fv", "v1.2.3", false).unwrap();
    assert_eq!(v, "v1.4.0", "§G.4");
    let sha = s("g%2Fv", &v);

    let text = "include:\n  - project: g/v\n    ref: v1.2.3\n";
    let f = resolve_one(&ctx, text).await;
    let start = text.find("v1.2.3").unwrap();
    assert_eq!(f.status, Status::Updated, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(sha.as_str()));
    assert_eq!(
        f.edits,
        [
            Splice::replace(start, start + 6, sha.clone()),
            Splice::insert(start + 6, format!("  # {v}"))
        ]
    );

    let old = s("g%2Fv", "v1.2.3");
    let text = format!("include:\n  - project: g/v\n    ref: {old}  # v1.2.3\n");
    let f = resolve_one(&ctx, &text).await;
    let start = text.find(&old).unwrap();
    let c = text.rfind("v1.2.3").unwrap();
    assert_eq!(f.status, Status::Updated, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(sha.as_str()));
    assert_eq!(
        f.edits,
        [
            Splice::replace(start, start + 40, sha),
            Splice::replace(c, c + 6, v)
        ]
    );
}

/// P-update-consistent: the written version equals pin-core's
/// `pick_latest_stable` over the fake list (or the current version, pinned,
/// when there is none), with and without `--update-major`.
#[tokio::test]
async fn update_respects_allow_major() {
    let fakes = start_fakes().await;
    for allow_major in [false, true] {
        let ctx = update_ctx(&fakes, allow_major);
        for cur in ["1.0.0", "1.1.0", "2.0.0", "v1.2.3"] {
            let (proj, enc) = if cur.starts_with('v') {
                ("g/v", "g%2Fv")
            } else {
                ("g/p", "g%2Fp")
            };
            let text = format!("component: gitlab.com/{proj}/c@{cur}\n");
            let f = resolve_one(&ctx, &text).await;
            let (status, want) = match picked(enc, cur, allow_major) {
                Some(v) => (Status::Updated, v),
                None => (Status::Pinned, cur.to_string()),
            };
            let new = format!("gitlab.com/{proj}/c@{}", s(enc, &want));
            let end = text.len() - 1;
            let case = format!("{cur} allow_major={allow_major}");
            assert_eq!(f.status, status, "{case}: {:?}", f.reason);
            assert_eq!(f.new.as_deref(), Some(new.as_str()), "{case}");
            assert_eq!(
                f.edits.last(),
                Some(&Splice::insert(end, format!("  # {want}"))),
                "{case}"
            );
        }
    }
}

/// Branches are pinned (no list request); catalog-managed versions and a
/// branch comment stay untouched by `--update`.
#[tokio::test]
async fn update_branch_and_catalog_untouched() {
    let fakes = start_fakes().await;
    let ctx = update_ctx(&fakes, true);
    let f = resolve_one(&ctx, "component: gitlab.com/g/p/c@main\n").await;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    let text = format!(
        "component: gitlab.com/g/p/c@{}  # main\n",
        s("g%2Fp", "main")
    );
    let f = resolve_one(&ctx, &text).await;
    assert_eq!(f.status, Status::Ok, "{:?}", f.reason);
    let f = resolve_one(&ctx, "include:\n  project: g/p\n  ref: main\n").await;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    let before = requests(&fakes).await;
    for v in ["~latest", "1.0"] {
        let f = resolve_one(&ctx, &format!("component: gitlab.com/g/p/c@{v}\n")).await;
        assert_eq!(f.status, Status::Skipped, "{v}");
        assert_eq!(f.reason.as_deref(), Some("catalog-managed version"), "{v}");
    }
    assert_eq!(requests(&fakes).await, before);
    let paths = request_paths(&fakes).await;
    assert!(
        !paths.iter().any(|p| p.ends_with("/repository/tags")),
        "{paths:?}"
    );
}

/// A tag-list failure is `unresolved (tag list: <client text>)`.
#[tokio::test]
async fn update_tag_list_error() {
    let fakes = start_fakes().await;
    let f = resolve_one(
        &update_ctx(&fakes, false),
        "component: gitlab.com/g/broken/c@1.0.0\n",
    )
    .await;
    let e = gitlab_client(&fakes).tags("g/broken").await.unwrap_err();
    assert_eq!(f.status, Status::Unresolved);
    assert_eq!(f.reason.as_deref(), Some(format!("tag list: {e}").as_str()));
    assert!(
        f.reason
            .as_deref()
            .unwrap()
            .starts_with("tag list: gitlab api: 500"),
        "{:?}",
        f.reason
    );
    assert!(f.edits.is_empty());
}

/// A pinned ref without a version comment stays `ok` under `--update`, no
/// request.
#[tokio::test]
async fn update_pinned_without_comment_stays_ok() {
    let fakes = start_fakes().await;
    let ctx = update_ctx(&fakes, true);
    for text in [
        format!("component: gitlab.com/g/p/c@{SHA0}\n"),
        format!("include:\n  project: g/p\n  ref: {SHA0}\n"),
        format!("component: gitlab.com/g/p/c@{SHA0}  # keep this note\n"),
    ] {
        let f = resolve_one(&ctx, &text).await;
        assert_eq!(f.status, Status::Ok, "{text:?}: {:?}", f.reason);
        assert!(f.edits.is_empty(), "{text:?}");
    }
    assert_eq!(requests(&fakes).await, 0);
}

/// M4b-2 T11: a fixed "now" so §G.4's OLD tags are old and YOUNG ones young.
fn age_now() -> i64 {
    pin_core::ver::age::parse_rfc3339_unix("2026-11-20T00:00:00Z").unwrap()
}

/// A Ctx with `--update --min-age-days d`, `pin.release-age-unknown = unknown`
/// and the fake GitLab as primary `primary`.
fn age_ctx(fakes: &common::Fakes, d: u32, unknown: AgePolicy, primary: &str) -> Ctx {
    let update = UpdatePolicy {
        enabled: true,
        min_age_days: d,
        unknown_age: unknown,
        ..UpdatePolicy::for_tests()
    };
    Ctx::new(update, age_now(), env()).with_gitlab(primary, Ok(gitlab_client(fakes)))
}

/// Assert `f` is `updated` to `{prefix}{S(enc, v)}` with comment `v`.
fn assert_updated_to(f: &pin_core::plugin::Finding, prefix: &str, enc: &str, v: &str) {
    let new = format!("{prefix}{}", s(enc, v));
    assert_eq!(f.status, Status::Updated, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(new.as_str()));
    assert!(
        matches!(f.edits.last(), Some(e) if *e == Splice::insert(e.start, format!("  # {v}"))),
        "{:?}",
        f.edits
    );
}

/// The guard skips a too-young newest tag and takes the newest old one.
#[tokio::test]
async fn age_guard_picks_old_enough() {
    let fakes = start_fakes().await;
    let ctx = age_ctx(&fakes, 14, AgePolicy::Allow, "gitlab.com");
    let f = resolve_one(&ctx, "component: gitlab.com/g/p/c@1.0.0\n").await;
    assert_updated_to(&f, "gitlab.com/g/p/c@", "g%2Fp", "1.1.0");
}

/// No old-enough candidate: `skipped (release age: no candidate ≥ Nd)`.
#[tokio::test]
async fn age_guard_no_candidate_skips() {
    let fakes = start_fakes().await;
    let ctx = age_ctx(&fakes, 400, AgePolicy::Allow, "gitlab.com");
    let f = resolve_one(&ctx, "component: gitlab.com/g/p/c@1.1.0\n").await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(
        f.reason.as_deref(),
        Some("release age: no candidate ≥ 400d")
    );
    assert!(f.edits.is_empty());
}

/// A lightweight tag (no `created_at`) counts as old enough under `allow`.
#[tokio::test]
async fn age_unknown_allow_updates() {
    let fakes = start_fakes().await;
    let ctx = age_ctx(&fakes, 14, AgePolicy::Allow, "gitlab.com");
    let f = resolve_one(&ctx, "component: gitlab.com/g/v/c@v1.2.3\n").await;
    assert_updated_to(&f, "gitlab.com/g/v/c@", "g%2Fv", "v1.3.0");
}

/// Under `block` an unknown newest candidate names the host and the key;
/// when the newest candidate is dated (g/v: v1.4.0 young, v1.3.0 unknown)
/// the reason is the dated one (as `pick_dated_table` row 1.1.0/14/block).
#[tokio::test]
async fn age_unknown_block_skips() {
    let fakes = start_fakes().await;
    let ctx = age_ctx(&fakes, 14, AgePolicy::Block, "gitlab.com");
    let f = resolve_one(&ctx, "component: gitlab.com/g/light/c@1.0.0\n").await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(
        f.reason.as_deref(),
        Some("release age unknown (gitlab.com; pin.release-age-unknown = block)")
    );
    assert!(f.edits.is_empty());
    let f = resolve_one(&ctx, "component: gitlab.com/g/v/c@v1.2.3\n").await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(f.reason.as_deref(), Some("release age: no candidate ≥ 14d"));
}

/// An include's unknown-age reason names the primary host.
#[tokio::test]
async fn age_unknown_block_include_names_primary() {
    let fakes = start_fakes().await;
    let ctx = age_ctx(&fakes, 14, AgePolicy::Block, "gitlab.example");
    let f = resolve_one(&ctx, "include:\n  project: g/light\n  ref: 1.0.0\n").await;
    assert_eq!(f.status, Status::Skipped);
    assert_eq!(
        f.reason.as_deref(),
        Some("release age unknown (gitlab.example; pin.release-age-unknown = block)")
    );
}

/// `min_age_days = 0`: no guard, the newest compatible tag (young or
/// unknown) is taken even under `block`.
#[tokio::test]
async fn age_guard_off_by_default() {
    let fakes = start_fakes().await;
    let ctx = age_ctx(&fakes, 0, AgePolicy::Block, "gitlab.com");
    let f = resolve_one(&ctx, "component: gitlab.com/g/p/c@1.0.0\n").await;
    assert_updated_to(&f, "gitlab.com/g/p/c@", "g%2Fp", "1.2.0");
    let f = resolve_one(&ctx, "component: gitlab.com/g/light/c@1.0.0\n").await;
    assert_updated_to(&f, "gitlab.com/g/light/c@", "g%2Flight", "1.1.0");
}

// ── M4b-3 T7: moved-tag guard on the update path (D82) ──────────────

/// `component: gitlab.com/g/p/moved@{SHA0}  # 1.1.0` (1.1.0 resolves to
/// S(g%2Fp, 1.1.0) ≠ SHA0: the current tag has moved).
fn moved_component() -> String {
    format!("component: gitlab.com/g/p/moved@{SHA0}  # 1.1.0\n")
}

/// Assert `f` is `updated` from [`moved_component`] to 1.2.0: the token and
/// the comment item replaced.
fn assert_moved_updated(f: &pin_core::plugin::Finding, text: &str) {
    let new = format!("gitlab.com/g/p/moved@{}", s("g%2Fp", "1.2.0"));
    let c = text.rfind("1.1.0").unwrap();
    assert_eq!(f.status, Status::Updated, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(new.as_str()));
    assert_eq!(
        f.edits,
        [
            Splice::replace(11, text.find("  #").unwrap(), new),
            Splice::replace(c, c + 5, "1.2.0")
        ]
    );
}

/// Final review M1 (orchestrator, D82): a bump away from a moved exact tag
/// is blocked like the re-pin (the candidate may be the attacker's too):
/// `unresolved` with the verdict's text, nothing written.
#[tokio::test]
async fn update_away_from_moved_exact_is_unresolved() {
    let fakes = start_fakes().await;
    let text = moved_component();
    let f = resolve_one(&update_ctx(&fakes, false), &text).await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{} — possible supply-chain attack; verify it, then re-run with --accept-moved",
            moved_head("g%2Fp", "1.1.0")
        ))
    );
    assert!(f.edits.is_empty());
    assert_eq!(f.new, None);
}

/// `--accept-moved` releases the blocked bump: `updated` with a warning
/// naming the move.
#[tokio::test]
async fn update_away_from_moved_exact_accepted_warns() {
    let fakes = start_fakes().await;
    let text = moved_component();
    let ctx = update_ctx(&fakes, false).with_moved(moved(MovedSpec {
        accept: true,
        ..MovedSpec::for_tests()
    }));
    let f = resolve_one(&ctx, &text).await;
    assert_moved_updated(&f, &text);
    assert_eq!(f.notice, Notice::Warn);
    assert_eq!(
        f.reason.as_deref(),
        Some("tag moved: 1.1.0 was e3262fdd0914, now a49a65de7a43; updated to 1.2.0")
    );
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{}; updated to 1.2.0",
            moved_head("g%2Fp", "1.1.0")
        ))
    );
}

/// A rule making the move quiet: `updated`, the note quiet.
#[tokio::test]
async fn update_away_from_moved_floating_is_quiet() {
    let fakes = start_fakes().await;
    let text = moved_component();
    let ctx = update_ctx(&fakes, false).with_moved(moved(MovedSpec {
        rules: vec![rule(r"^gitlab\.com/g/p/", MoveAction::Quiet)],
        ..MovedSpec::for_tests()
    }));
    let f = resolve_one(&ctx, &text).await;
    assert_moved_updated(&f, &text);
    assert_eq!(f.notice, Notice::Quiet);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{}; updated to 1.2.0",
            moved_head("g%2Fp", "1.1.0")
        ))
    );
}

/// The release-age guard blocks the bump of a moved exact tag: the move
/// decides (`unresolved`), not `skipped (release age …)`.
#[tokio::test]
async fn update_age_blocked_moved_exact_is_unresolved() {
    let fakes = start_fakes().await;
    let text = moved_component();
    let ctx = age_ctx(&fakes, 400, AgePolicy::Allow, "gitlab.com");
    let f = resolve_one(&ctx, &text).await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{} — possible supply-chain attack; verify it, then re-run with --accept-moved",
            moved_head("g%2Fp", "1.1.0")
        ))
    );
    assert!(f.edits.is_empty());
    assert_eq!(f.new, None);
}

/// Same under `git_exact = warn`: the current tag is re-pinned with a
/// warning (token only, the comment stays).
#[tokio::test]
async fn update_age_blocked_moved_warn_repins_current() {
    let fakes = start_fakes().await;
    let text = moved_component();
    let ctx = age_ctx(&fakes, 400, AgePolicy::Allow, "gitlab.com").with_moved(moved(MovedSpec {
        git_exact: MoveAction::Warn,
        ..MovedSpec::for_tests()
    }));
    let f = resolve_one(&ctx, &text).await;
    let new = format!("gitlab.com/g/p/moved@{}", s("g%2Fp", "1.1.0"));
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(f.new.as_deref(), Some(new.as_str()));
    assert_eq!(
        f.edits,
        [Splice::replace(11, text.find("  #").unwrap(), new)]
    );
    assert_eq!(f.notice, Notice::Warn);
    assert_eq!(
        f.reason.as_deref().map(str::to_string),
        Some(format!(
            "{}; re-pinned (moved-tags.git-exact = warn)",
            moved_head("g%2Fp", "1.1.0")
        ))
    );
}

/// Guard: an unmoved current blocked by the release age still skips as
/// in M4b-2.
#[tokio::test]
async fn update_age_blocked_unmoved_still_skips() {
    let fakes = start_fakes().await;
    let text = format!(
        "component: gitlab.com/g/p/same@{}  # 1.1.0\n",
        s("g%2Fp", "1.1.0")
    );
    let ctx = age_ctx(&fakes, 400, AgePolicy::Allow, "gitlab.com");
    let f = resolve_one(&ctx, &text).await;
    assert_eq!(f.status, Status::Skipped, "{:?}", f.reason);
    assert_eq!(
        f.reason.as_deref(),
        Some("release age: no candidate ≥ 400d")
    );
    assert!(f.edits.is_empty());
    assert_eq!(f.notice, Notice::Plain);
}

// ── M4b-3 T8: Q3 — a comment-derived not-found names the comment (D85) ──

/// A Ctx whose GitLab `gitlab.com` (primary) is the server at `uri`.
fn ctx_at(uri: String) -> Ctx {
    let client = pin_core::gitlab::GitLabClient::new(uri, None, false);
    Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
        .with_gitlab("gitlab.com", Ok(client))
}

/// A typo in the version comment after a SHA (component and include): the
/// not-found names the comment and why it matters. The fake GitLab knows
/// every branch, so an empty MockServer (every ref 404) stands in for it.
#[tokio::test]
async fn comment_typo_explains_why() {
    let empty = wiremock::MockServer::start().await;
    let ctx = ctx_at(empty.uri());
    for text in [
        format!("component: gitlab.com/g/p/c@{SHA0}  # TODO\n"),
        format!("include:\n  project: g/p\n  ref: {SHA0}  # TODO\n"),
    ] {
        let f = resolve_one(&ctx, &text).await;
        assert_eq!(f.status, Status::Unresolved, "{text:?}");
        assert_eq!(
            f.reason.as_deref(),
            Some(
                "g/p:TODO not found (no tag or branch) — the comment \"# TODO\" after a pinned SHA is read as its version (--update would overwrite it); correct it, or move the note to its own line"
            ),
            "{text:?}"
        );
        assert!(f.edits.is_empty(), "{text:?}");
    }
}

/// An unpinned reference that does not exist: the client's text alone.
#[tokio::test]
async fn unpinned_not_found_has_no_hint() {
    let fakes = start_fakes().await;
    let f = resolve_one(
        &component_ctx(&fakes),
        "component: gitlab.com/g/missing/c@1.0.0\n",
    )
    .await;
    assert_eq!(f.status, Status::Unresolved);
    assert_eq!(
        f.reason.as_deref(),
        Some("g/missing:1.0.0 not found (no tag or branch)")
    );
}

/// Other errors on a comment-derived version carry no hint (a closed port:
/// network error; a dropped MockServer returns to wiremock's pool and keeps
/// answering 404).
#[tokio::test]
async fn comment_other_errors_have_no_hint() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let uri = format!("http://127.0.0.1:{port}");
    let text = format!("component: gitlab.com/g/p/c@{SHA0}  # 1.0.0\n");
    let f = resolve_one(&ctx_at(uri), &text).await;
    assert_eq!(f.status, Status::Unresolved);
    let reason = f.reason.unwrap();
    assert!(
        reason.starts_with("gitlab api: network error: "),
        "{reason}"
    );
    assert!(!reason.contains("the comment"), "{reason}");
}

// ── M4b-3 T16: release dates and the commit-date fallback (D83, D84) ──

/// A Ctx with `--update --min-age-days d`, `pin.release-age-unknown`,
/// `pin.release-age-releases` and `pin.release-age-undated` on the fake GitLab as
/// `gitlab.com` (NOW = `age_now()`).
fn dates_ctx(
    fakes: &common::Fakes,
    d: u32,
    unknown: AgePolicy,
    releases: bool,
    undated: Undated,
    update: bool,
) -> Ctx {
    let update = UpdatePolicy {
        enabled: update,
        min_age_days: d,
        unknown_age: unknown,
        releases,
        undated,
        ..UpdatePolicy::for_tests()
    };
    Ctx::new(update, age_now(), env()).with_gitlab("gitlab.com", Ok(gitlab_client(fakes)))
}

/// The `/releases` requests the fake GitLab received.
async fn release_requests(fakes: &common::Fakes) -> usize {
    request_paths(fakes)
        .await
        .iter()
        .filter(|p| p.ends_with("/releases"))
        .count()
}

/// (project, min_age_days, releases, undated, unknown, the written version
/// or the skip reason).
type DatesRow = (
    &'static str,
    u32,
    bool,
    Undated,
    AgePolicy,
    Result<&'static str, &'static str>,
);

/// §G.5 literal rows (cur 1.0.0 on g/rel, d = 14 unless noted) and the
/// T13 review M1 row (g/backdated: an OLD annotated tag with a YOUNG
/// release is too young; without releases its tagger date passes).
#[tokio::test]
async fn release_dates_fill_undated_tags() {
    use AgePolicy::{Allow, Block};
    use Undated::{CommitDate, Unknown};
    let rows: [DatesRow; 8] = [
        ("g/rel", 14, true, Unknown, Block, Ok("1.1.0")),
        ("g/rel", 14, false, CommitDate, Block, Ok("1.2.0")),
        ("g/rel", 14, true, CommitDate, Block, Ok("1.1.0")),
        ("g/rel", 14, true, Unknown, Allow, Ok("1.4.0")),
        (
            "g/rel",
            14,
            false,
            Unknown,
            Block,
            Err("release age unknown (gitlab.com; pin.release-age-unknown = block)"),
        ),
        ("g/rel", 0, true, Unknown, Block, Ok("1.4.0")),
        (
            "g/backdated",
            14,
            true,
            Unknown,
            Allow,
            Err("release age: no candidate ≥ 14d"),
        ),
        ("g/backdated", 14, false, Unknown, Allow, Ok("1.1.0")),
    ];
    for (p, d, releases, undated, unknown, want) in rows {
        let fakes = start_fakes().await;
        let ctx = dates_ctx(&fakes, d, unknown, releases, undated, true);
        let text = format!("component: gitlab.com/{p}/c@1.0.0\n");
        let f = resolve_one(&ctx, &text).await;
        let row = format!("{p} d={d} releases={releases} {undated:?} {unknown:?}");
        match want {
            Ok(v) => {
                let enc = p.replace('/', "%2F");
                assert_eq!(f.status, Status::Updated, "{row}: {:?}", f.reason);
                let new = format!("gitlab.com/{p}/c@{}", s(&enc, v));
                assert_eq!(f.new.as_deref(), Some(new.as_str()), "{row}");
            }
            Err(r) => {
                assert_eq!(f.status, Status::Skipped, "{row}");
                assert_eq!(f.reason.as_deref(), Some(r), "{row}");
                assert!(f.edits.is_empty(), "{row}");
            }
        }
        let asked = release_requests(&fakes).await;
        assert_eq!(
            asked,
            usize::from(d > 0 && releases),
            "{row}: /releases requests"
        );
    }
}

/// The oracle's dates of project `p` (URL-encoded) under the settings, from
/// the fake tables: a release present (guard on, releases on) → the later
/// of the tag date and the release's max(created_at, released_at); else the
/// tag's `created_at`; else (commit-date, guard on) the commit date.
fn oracle_fill(p: &str, d: u32, releases: bool, undated: Undated) -> Vec<(String, Option<i64>)> {
    let date = |s: &str| pin_core::ver::age::parse_rfc3339_unix(s).unwrap();
    let rel = |n: &str| {
        common::fake_releases(p)
            .into_iter()
            .filter(|(t, _, _)| *t == n)
            .map(|(_, c, r)| date(c.unwrap()).max(date(r.unwrap())))
            .max()
    };
    common::fake_tag_list(p)
        .into_iter()
        .map(|(n, created)| {
            let tag = created.map(date);
            let by_release = (d > 0 && releases).then(|| rel(&n)).flatten();
            let v = match (tag, by_release) {
                (t, Some(r)) => Some(t.map_or(r, |t| t.max(r))),
                (Some(t), None) => Some(t),
                (None, None) if d > 0 && undated == Undated::CommitDate => {
                    Some(date(common::fake_commit_date(p, &n)))
                }
                (None, None) => None,
            };
            (n, v)
        })
        .collect()
}

/// P-dates: ∀ releases × undated × unknown × d over g/rel, g/backdated,
/// g/p and g/light (cur 1.0.0): the row is `pick_dated` over the oracle's
/// dates (To → updated to that tag, Blocked → skipped with its reason,
/// Keep → pinned to the current tag).
#[tokio::test]
async fn release_dates_match_oracle() {
    use pin_core::ver::age::{Pick, pick_dated};
    let fakes = start_fakes().await;
    for releases in [false, true] {
        for undated in [Undated::Unknown, Undated::CommitDate] {
            for unknown in [AgePolicy::Allow, AgePolicy::Block] {
                for d in [0, 14] {
                    let ctx = dates_ctx(&fakes, d, unknown, releases, undated, true);
                    for p in ["g/rel", "g/backdated", "g/p", "g/light"] {
                        let enc = p.replace('/', "%2F");
                        let tags = oracle_fill(&enc, d, releases, undated);
                        let u = ctx.policy().base().update.clone();
                        let want = pick_dated("1.0.0", &tags, &u, age_now(), "gitlab.com");
                        let text = format!("component: gitlab.com/{p}/c@1.0.0\n");
                        let f = resolve_one(&ctx, &text).await;
                        let row = format!("{p} d={d} {releases} {undated:?} {unknown:?}");
                        match want {
                            Pick::To(v) => {
                                assert_eq!(f.status, Status::Updated, "{row}: {:?}", f.reason);
                                let new = format!("gitlab.com/{p}/c@{}", s(&enc, &v));
                                assert_eq!(f.new.as_deref(), Some(new.as_str()), "{row}");
                            }
                            Pick::Blocked(r) => {
                                assert_eq!(f.status, Status::Skipped, "{row}");
                                assert_eq!(f.reason.as_deref(), Some(r.as_str()), "{row}");
                            }
                            Pick::Keep => {
                                assert_eq!(f.status, Status::Pinned, "{row}: {:?}", f.reason);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// D83 as amended by T13 review M1: the release list is asked once per
/// project per run whenever `--update`, a version with a newer candidate
/// (final review L2), the guard and `pin.release-age-releases` are on (also
/// for a fully dated list, g/p), and never otherwise.
#[tokio::test]
async fn releases_requested_only_when_needed() {
    let two_rel = "component: gitlab.com/g/rel/c@1.0.0\ninclude:\n  project: g/rel\n  ref: 1.0.0\n";
    let rows: [(&str, u32, bool, bool, usize); 7] = [
        // final review L2: already at the newest (1.2.0; 2.0.0 is a major
        // away): no candidate, no release list
        ("component: gitlab.com/g/p/c@1.2.0\n", 14, true, true, 0),
        // (text, d, releases, update, /releases requests)
        ("component: gitlab.com/g/rel/c@1.0.0\n", 0, true, true, 0),
        ("component: gitlab.com/g/rel/c@1.0.0\n", 14, false, true, 0),
        ("component: gitlab.com/g/rel/c@1.0.0\n", 14, true, false, 0),
        (
            "include:\n  project: g/rel\n  ref: main\n",
            14,
            true,
            true,
            0,
        ),
        ("component: gitlab.com/g/p/c@1.0.0\n", 14, true, true, 1),
        (two_rel, 14, true, true, 1),
    ];
    for (text, d, releases, update, want) in rows {
        let fakes = start_fakes().await;
        let ctx = dates_ctx(
            &fakes,
            d,
            AgePolicy::Allow,
            releases,
            Undated::Unknown,
            update,
        );
        for f in resolve_all(&ctx, text).await {
            assert!(
                matches!(f.status, Status::Pinned | Status::Updated),
                "{text:?}: {:?} {:?}",
                f.status,
                f.reason
            );
        }
        assert_eq!(
            release_requests(&fakes).await,
            want,
            "{text:?} d={d} releases={releases} update={update}"
        );
    }
}

/// Final review L2: a release list that would fail (403) is never asked
/// for a ref without a newer candidate: pinned at the newest stays `ok`,
/// an unpinned newest is pinned; no `/releases` request.
#[tokio::test]
async fn release_list_not_needed_at_the_newest_tag() {
    let fakes = start_fakes().await;
    wiremock::Mock::given(wiremock::matchers::path("/projects/g%2Fp/releases"))
        .respond_with(wiremock::ResponseTemplate::new(403))
        .with_priority(1)
        .mount(&fakes.gitlab)
        .await;
    let ctx = dates_ctx(&fakes, 14, AgePolicy::Allow, true, Undated::Unknown, true);
    let text = format!(
        "component: gitlab.com/g/p/c@{}  # 1.2.0\n",
        s("g%2Fp", "1.2.0")
    );
    let f = resolve_one(&ctx, &text).await;
    assert_eq!(f.status, Status::Ok, "{:?}", f.reason);
    assert!(f.edits.is_empty());
    let f = resolve_one(&ctx, "component: gitlab.com/g/p/c@1.2.0\n").await;
    assert_eq!(f.status, Status::Pinned, "{:?}", f.reason);
    assert_eq!(release_requests(&fakes).await, 0);
}

/// A failing release list is `unresolved (releases: …)`: a 500, and a 403
/// with the text naming both fixes (T13 review L1).
#[tokio::test]
async fn release_list_error_is_unresolved() {
    let fakes = start_fakes().await;
    let ctx = dates_ctx(&fakes, 14, AgePolicy::Allow, true, Undated::Unknown, true);
    let f = resolve_one(&ctx, "component: gitlab.com/g/brokenrel/c@1.0.0\n").await;
    assert_eq!(f.status, Status::Unresolved);
    assert_eq!(
        f.reason.as_deref(),
        Some("releases: gitlab api: 500 Internal Server Error")
    );
    assert!(f.edits.is_empty());
    wiremock::Mock::given(wiremock::matchers::path("/projects/g%2Fp/releases"))
        .respond_with(wiremock::ResponseTemplate::new(403))
        .with_priority(1)
        .mount(&fakes.gitlab)
        .await;
    let f = resolve_one(&ctx, "component: gitlab.com/g/p/c@1.0.0\n").await;
    assert_eq!(f.status, Status::Unresolved);
    assert_eq!(
        f.reason.as_deref(),
        Some(
            "releases: not readable (403) — the token needs read access to releases, \
             or set pin.release-age-releases = false"
        )
    );
}

/// T19: the fake registry serves the chart repos of §G.3 like ghcr: the OCI
/// Accept is required, a `+` is `_` in the tag, an image config is no chart.
#[tokio::test]
async fn fake_chart_repos_answer_like_ghcr() {
    let fakes = start_fakes().await;
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
        .with_oci(Ok(registry_client(&fakes)));
    let chart = |n: &str| ChartRef::parse(&format!("oci://ghcr.io/org/charts/{n}")).unwrap();
    assert_eq!(
        ctx.oci_chart_digest(&chart("app"), "1.0.0").await.unwrap(),
        chart_digest_of("app", "1.0.0")
    );
    assert_eq!(
        ctx.oci_chart_digest(&chart("notachart"), "1.0.0")
            .await
            .unwrap_err()
            .to_string(),
        "unresolved: not a helm chart: config media type application/vnd.oci.image.config.v1+json"
    );
    assert_eq!(
        ctx.oci_chart_digest(&chart("indexed"), "1.0.0")
            .await
            .unwrap_err()
            .to_string(),
        "unresolved: not a helm chart: application/vnd.oci.image.index.v1+json"
    );
    assert!(
        ctx.oci_chart_digest(&chart("app"), "1.1.1_build.5")
            .await
            .is_ok()
    );
    // `+` is not a tag: the registry (and the fake) only know `_`
    let client = registry_client(&fakes);
    let plus = chart("app").image_ref(Some("1.1.1+build.5"));
    assert_eq!(
        client.chart_digest(&plus).await.unwrap_err().to_string(),
        "unresolved: org/charts/app:1.1.1+build.5 not found"
    );
    assert!(
        ctx.oci_chart_digest(&chart("missing"), "1.0.0")
            .await
            .unwrap_err()
            .to_string()
            .ends_with("org/charts/missing:1.0.0 not found")
    );
    assert_eq!(
        ctx.oci_chart_digest(&chart("badheader"), "1.0.0")
            .await
            .unwrap_err()
            .to_string(),
        "unresolved: manifest digest mismatch at /v2/org/charts/badheader/manifests/1.0.0"
    );
    let tags = ctx
        .oci_tags(&ImageRef::parse("ghcr.io/org/charts/app").unwrap())
        .await
        .unwrap();
    assert_eq!(tags, fake_chart_tags("app"));
    assert_eq!(
        tags,
        [
            "0.9.0",
            "1.0.0",
            "1.1.0",
            "1.2.0",
            "2.0.0",
            "1.3.0-rc.1",
            "v1.9.0",
            "latest",
            "1.1.1_build.5"
        ]
    );
}

/// A scratch directory removed when dropped, also while a test unwinds (N2).
struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// T19: `pin_once` refuses a literal chart on a host the fakes do not serve
/// (as it does for images); a templated chart host is not checked.
#[tokio::test]
#[should_panic(expected = "unmapped registry host registry.example.org")]
async fn pin_once_panics_on_an_unmapped_chart_host() {
    let fakes = start_fakes().await;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!(".tmp/unmapped-chart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _scratch = Scratch(dir.clone());
    let p = dir.join("ci.yml");
    std::fs::write(
        &p,
        "j:\n  script:\n    - helm pull oci://registry.example.org/org/charts/app\n",
    )
    .unwrap();
    pin_once(&fakes, &p, Mode::Pin).await;
}

// ---- M7 helm-oci policy (T20) -------------------------------------------

const HC: &str = "oci://ghcr.io/org/charts";

/// `j:\n  script:\n    - {item}\n`.
fn script_item(item: &str) -> String {
    format!("j:\n  script:\n    - {item}\n")
}

/// Every helm-oci target of `text` (the kind switch does not apply: the
/// kind is enabled in M7.T24), resolved by the plugin.
async fn resolve_helm(ctx: &Ctx, text: &str) -> Vec<pin_core::plugin::Finding> {
    let p = GitlabCi;
    let src = Source::new(Path::new("x.yml"), text);
    let mut out = Vec::new();
    for t in pin_gitlab_ci::discover::discover(text).unwrap() {
        let is_helm = match &t {
            PinTarget::HelmOci { .. } => true,
            PinTarget::Unsupported { kind, .. } => *kind == pin_gitlab_ci::HELM_OCI,
            _ => false,
        };
        if is_helm {
            out.push(p.resolve(ctx, &src, &t).await);
        }
    }
    out
}

fn helm_ctx(fakes: &Fakes) -> Ctx {
    Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env())
        .with_oci(Ok(registry_client(fakes)))
}

/// C5 (M8b, rows B28–B31): a `--version` range becomes the highest matching
/// version of the tag list, and the chart word gets its digest.
#[tokio::test]
async fn helm_range_resolves() {
    let fakes = start_fakes().await;
    let ctx = helm_ctx(&fakes);
    let a = format!("{HC}/app");
    let zero = format!("sha256:{}", "0".repeat(64));
    let with_reason = |mut row: HRow, reason: &str| {
        row.4 = Some(reason.to_string());
        row
    };
    // B30 first: these send no request
    let skipped = [
        (
            "not editable",
            format!("helm pull {a} --version ~1.'2'"),
            "~1.2",
        ),
        (
            "digest",
            format!("helm pull {a}@{zero} --version ~1.2"),
            "~1.2",
        ),
        (
            "no range",
            format!("helm pull {a} --version nightly"),
            "nightly",
        ),
    ]
    .map(|(name, item, range)| {
        let row = hrow(name, item, Status::Skipped, &[]);
        with_reason(row, &format!("version range {range}"))
    });
    check_helm_rows(&ctx, skipped.to_vec()).await;
    assert!(fakes.registry.received_requests().await.unwrap().is_empty());

    // (row, item, --version token, its replacement, range, picked version, tag)
    let rows = [
        (
            "28",
            "helm install r CHART --version ~1.2",
            "~1.2",
            "1.2.0",
            "~1.2",
            "1.2.0",
            "1.2.0",
        ),
        (
            "29 quoted",
            "helm install r CHART --version '>=1 <2'",
            "'>=1 <2'",
            "'1.2.0'",
            ">=1 <2",
            "1.2.0",
            "1.2.0",
        ),
        (
            "29 equals",
            "helm install r CHART --version=^1",
            "^1",
            "1.2.0",
            "^1",
            "1.2.0",
            "1.2.0",
        ),
        (
            "29 double",
            "helm pull --version \"1.x\" CHART",
            "\"1.x\"",
            "\"1.2.0\"",
            "1.x",
            "1.2.0",
            "1.2.0",
        ),
        (
            "star",
            "helm pull CHART --version '*'",
            "'*'",
            "'2.0.0'",
            "*",
            "2.0.0",
            "2.0.0",
        ),
        (
            "31",
            "helm pull CHART --version ~1.1",
            "~1.1",
            "1.1.1+build.5",
            "~1.1",
            "1.1.1+build.5",
            "1.1.1_build.5",
        ),
    ];
    for (name, item, old, new, range, picked, tag) in rows {
        let item = item.replace("CHART", &a);
        let edits = [
            (a.clone(), format!("{a}@{}", d(tag))),
            (old.to_string(), new.to_string()),
        ];
        let row = hrow(name, item.clone(), Status::Pinned, &edits);
        let reason = format!("--version {range} -> {picked}");
        check_helm_rows(&ctx, vec![with_reason(row, &reason)]).await;
        // the result is settled: `ok`, no edit
        assert_eq!(
            assert_helm_edits_exact(&ctx, name, &script_item(&item)).await,
            1
        );
    }

    let none = hrow(
        "no match",
        format!("helm pull {a} --version ~9"),
        Status::Unresolved,
        &[],
    );
    let why = "no version of org/charts/app matches ~9";
    check_helm_rows(&ctx, vec![with_reason(none, why)]).await;
}

/// §D rows 14, 16, 18, 21–24, 34, 44, 49, 52 (+ review nit n1): skips that
/// send no request.
#[tokio::test]
async fn helm_skips_without_request() {
    let fakes = start_fakes().await;
    let ctx = helm_ctx(&fakes);
    let sha = "a".repeat(64);
    let push_pull = "a:\n  script:\n    - helm push app.tgz oci://ghcr.io/org/built\nb:\n  script:\n    - helm pull oci://ghcr.io/org/built/app --version 1.0.0\n".to_string();
    let one = |item: String| script_item(&item);
    let rows: Vec<(&str, String, Vec<&str>)> = vec![
        (
            "14 :range tag",
            one(format!("helm install r {HC}/app:1.1.0 --version ~1.2")),
            vec!["chart tag 1.1.0 and --version ~1.2 differ"],
        ),
        (
            "n1 latest",
            one(format!("helm install r {HC}/app:latest")),
            vec!["version range latest"],
        ),
        (
            "16",
            one(format!("helm install r {HC}/app:1.1.0 --version 1.0.0")),
            vec!["chart tag 1.1.0 and --version 1.0.0 differ"],
        ),
        (
            "18 chart",
            one("helm install r oci://ghcr.io/$ORG/charts/app".to_string()),
            vec!["templated reference"],
        ),
        (
            "18 version",
            one(format!("helm install r {HC}/app --version \"$V\"")),
            vec!["templated reference"],
        ),
        (
            "21",
            one(format!("helm install r --devel {HC}/app")),
            vec!["--devel without --version"],
        ),
        (
            "22",
            one(format!(
                "helm install r {HC}/app --version 1.0.0 --version 1.1.0"
            )),
            vec!["--version given twice"],
        ),
        (
            "23",
            one(format!("helm pull {HC}/app {HC}/lib --version 1.0.0")),
            vec!["several charts share one --version"; 2],
        ),
        (
            "24",
            one(format!("helm install r --frobnicate {HC}/app")),
            vec!["unknown helm flag --frobnicate before the chart"],
        ),
        (
            "34 root",
            one("helm pull oci://ghcr.io".to_string()),
            vec!["unparseable reference"],
        ),
        (
            "34 case",
            one("helm pull oci://ghcr.io/Org/App".to_string()),
            vec!["unparseable reference"],
        ),
        ("44", push_pull, vec!["pushed in this pipeline"]),
        (
            "49",
            one(format!(
                "helm pull {HC}/app:1.1.1_build.5 --version 1.1.1+build.5"
            )),
            vec!["chart tag 1.1.1_build.5 and --version 1.1.1+build.5 differ"],
        ),
        (
            "52 docker.io",
            one("helm pull oci://docker.io/nginx".to_string()),
            vec!["unparseable reference"],
        ),
        (
            "52 index",
            one("helm pull oci://index.docker.io/nginx".to_string()),
            vec!["unparseable reference"],
        ),
        (
            "digest tag",
            one(format!("helm pull {HC}/app@sha256:{sha} --version ~1")),
            vec!["version range ~1"],
        ),
    ];
    for (name, text, want) in rows {
        let got = resolve_helm(&ctx, &text).await;
        let reasons: Vec<_> = got
            .iter()
            .map(|f| f.reason.as_deref().unwrap_or("-"))
            .collect();
        assert_eq!(reasons, want, "row {name}: {text:?}");
        for f in &got {
            assert_eq!(f.status, Status::Skipped, "row {name}");
            assert_eq!(f.kind, "helm-oci");
            assert!(f.edits.is_empty() && f.new.is_none(), "row {name}");
        }
    }
    assert!(
        fakes.registry.received_requests().await.unwrap().is_empty(),
        "a skip sent a request"
    );
}

/// D95: `reference` and the `ignore` key are `oci://host/repo[:version]`,
/// the same for every form of one chart version.
#[tokio::test]
async fn helm_reference_is_canonical() {
    let fakes = start_fakes().await;
    let ctx = helm_ctx(&fakes);
    let sha = "a".repeat(64);
    let rows: Vec<(String, String)> = vec![
        (
            format!("helm pull {HC}/app:1.0.0@sha256:{sha}"),
            format!("{HC}/app:1.0.0"),
        ),
        (
            format!("helm pull {HC}/app@sha256:{sha} --version 1.0.0"),
            format!("{HC}/app:1.0.0"),
        ),
        (format!("helm pull {HC}/app"), format!("{HC}/app")),
        (
            format!("helm pull {HC}/app:1.1.1_build.5"),
            format!("{HC}/app:1.1.1+build.5"),
        ),
        (
            format!("helm pull {HC}/app --version 1.1.1+build.5"),
            format!("{HC}/app:1.1.1+build.5"),
        ),
        (
            "helm pull oci://ghcr.io/$ORG/c".to_string(),
            "oci://ghcr.io/$ORG/c".to_string(),
        ),
    ];
    for (item, want) in rows {
        let text = script_item(&item);
        let got = resolve_helm(&ctx, &text).await;
        assert_eq!(got.len(), 1, "{item}");
        assert_eq!(got[0].reference, want, "{item}");
        let targets = pin_gitlab_ci::discover::discover(&text).unwrap();
        assert_eq!(
            GitlabCi.ignore_key(&targets[0]).as_deref(),
            Some(want.as_str()),
            "{item}"
        );
    }
}

// ---- M7 helm-oci policy (T21) -------------------------------------------

type Found = pin_core::plugin::Finding;

fn helm_update_ctx(fakes: &Fakes, major: bool, age_days: u32, unknown: AgePolicy) -> Ctx {
    let update = UpdatePolicy {
        enabled: true,
        allow_major: major,
        min_age_days: age_days,
        unknown_age: unknown,
        ..UpdatePolicy::for_tests()
    };
    Ctx::new(update, pin_core::run::now_unix(), env()).with_oci(Ok(registry_client(fakes)))
}

/// The splice of the first `old` in `text`.
fn splice_of(text: &str, old: &str, new: String) -> Splice {
    let s = text
        .find(old)
        .unwrap_or_else(|| panic!("{old:?} not in {text:?}"));
    Splice::replace(s, s + old.len(), new)
}

fn d(r: &str) -> String {
    chart_digest_of("app", r)
}

/// One expectation: `(row, item, status, [(old, new)], reason)`.
type HRow = (
    String,
    String,
    Status,
    Vec<(String, String)>,
    Option<String>,
);

fn hrow(name: &str, item: String, status: Status, edits: &[(String, String)]) -> HRow {
    (name.to_string(), item, status, edits.to_vec(), None)
}

/// Resolve the one target of each row and compare status, edits (exact
/// splices, in order), `new` (= the chart splice) and `reason` when given.
async fn check_helm_rows(ctx: &Ctx, rows: Vec<HRow>) {
    for (name, item, status, edits, reason) in rows {
        let text = script_item(&item);
        let got = resolve_helm(ctx, &text).await;
        assert_eq!(got.len(), 1, "row {name}: {text:?}");
        let f: &Found = &got[0];
        assert_eq!(f.status, status, "row {name}: {:?}", f.reason);
        let mut want: Vec<Splice> = edits
            .iter()
            .map(|(old, new)| splice_of(&text, old, new.clone()))
            .collect();
        // the first listed edit is the chart word; the finding sorts by start
        let chart_new = want.first().map(|s| s.text.clone());
        want.sort_by_key(|s| s.start);
        assert_eq!(f.edits, want, "row {name}");
        if let Some(r) = reason {
            assert_eq!(f.reason.as_deref(), Some(r.as_str()), "row {name}");
        }
        assert_eq!(f.new, chart_new, "row {name}");
    }
}

/// §D rows 1, 2, 3, 5, 6, 13, 15, 17.
#[tokio::test]
async fn helm_pin_forms() {
    let fakes = start_fakes().await;
    let ctx = helm_ctx(&fakes);
    let a = format!("{HC}/app");
    let zero = format!("sha256:{}", "0".repeat(64));
    let ones = format!("sha256:{}", "1".repeat(64));
    let e = |old: &str, new: String| [(old.to_string(), new)];
    let mut r15 = hrow(
        "15",
        format!("helm pull {a} --version 1.2"),
        Status::Unresolved,
        &[],
    );
    r15.4 = Some("org/charts/app:1.2 not found".to_string());
    let rows = vec![
        hrow(
            "1",
            format!("helm install r {a} --version 1.0.0"),
            Status::Pinned,
            &e(&a, format!("{a}@{}", d("1.0.0"))),
        ),
        hrow(
            "2",
            format!("helm template d {a}:1.1.0"),
            Status::Pinned,
            &e(&format!("{a}:1.1.0"), format!("{a}:1.1.0@{}", d("1.1.0"))),
        ),
        hrow(
            "3",
            format!("helm show values {a}"),
            Status::Pinned,
            &e(&a, format!("{a}:2.0.0@{}", d("2.0.0"))),
        ),
        hrow(
            "5",
            format!("helm install r {a}:1.0.0@{zero}"),
            Status::Pinned,
            &e(
                &format!("{a}:1.0.0@{zero}"),
                format!("{a}:1.0.0@{}", d("1.0.0")),
            ),
        ),
        hrow("6", format!("helm pull {HC}/lib@{ones}"), Status::Ok, &[]),
        hrow(
            "13",
            format!("helm pull {a} --version 1.1.1+build.5"),
            Status::Pinned,
            &e(&a, format!("{a}@{}", d("1.1.1_build.5"))),
        ),
        r15,
        hrow(
            "17",
            format!("helm install r {a}:1.0.0 --version 1.0.0"),
            Status::Pinned,
            &e(&format!("{a}:1.0.0"), format!("{a}:1.0.0@{}", d("1.0.0"))),
        ),
        hrow(
            "order",
            format!("helm pull --version 1.0.0 {a}"),
            Status::Pinned,
            &e(&a, format!("{a}@{}", d("1.0.0"))),
        ),
    ];
    check_helm_rows(&ctx, rows).await;
}

/// §D rows 7–12 and 40.
#[tokio::test]
async fn helm_update_forms() {
    let fakes = start_fakes().await;
    let a = format!("{HC}/app");
    let pinned = format!("{a}@{}", d("1.0.0"));
    let upd = |old_chart: &str, to: &str, tag_form: bool| {
        let new_chart = if tag_form {
            format!("{a}:{to}@{}", d(to))
        } else {
            format!("{a}@{}", d(to))
        };
        [(old_chart.to_string(), new_chart)]
    };
    let both = |old_chart: &str, from: &str, to: &str| {
        let mut v = upd(old_chart, to, false).to_vec();
        v.push((from.to_string(), to.to_string()));
        v
    };
    let with_reason = |mut r: HRow, why: &str| {
        r.4 = Some(why.to_string());
        r
    };
    let item1 = format!("helm install r {a} --version 1.0.0");
    let ctx = helm_update_ctx(&fakes, false, 0, AgePolicy::Allow);
    check_helm_rows(
        &ctx,
        vec![
            with_reason(
                hrow(
                    "7",
                    item1.clone(),
                    Status::Updated,
                    &both(&a, "1.0.0", "1.2.0"),
                ),
                "--version 1.0.0 -> 1.2.0",
            ),
            hrow(
                "8",
                format!("helm template d {a}:1.1.0"),
                Status::Updated,
                &upd(&format!("{a}:1.1.0"), "1.2.0", true),
            ),
            with_reason(
                hrow(
                    "10",
                    format!("helm install r {pinned} --version 1.0.0"),
                    Status::Updated,
                    &both(&pinned, "1.0.0", "1.2.0"),
                ),
                "--version 1.0.0 -> 1.2.0",
            ),
            hrow(
                "lib no newer",
                format!("helm pull {HC}/lib --version 0.1.0"),
                Status::Pinned,
                &[(
                    format!("{HC}/lib"),
                    format!("{HC}/lib@{}", chart_digest_of("lib", "0.1.0")),
                )],
            ),
            hrow(
                "version first",
                format!("helm pull --version 1.0.0 {a}"),
                Status::Updated,
                &both(&a, "1.0.0", "1.2.0"),
            ),
            // L1: the update is not applied; the current version is pinned
            with_reason(
                hrow(
                    "40",
                    "helm install r oci://ghcr.io/org/charts/app --version 1.0.'0'".to_string(),
                    Status::Pinned,
                    &upd(&format!("{HC}/app"), "1.0.0", false),
                ),
                "update not applied: --version not editable",
            ),
        ],
    )
    .await;
    let major = helm_update_ctx(&fakes, true, 0, AgePolicy::Allow);
    check_helm_rows(
        &major,
        vec![with_reason(
            hrow(
                "9",
                item1.clone(),
                Status::Updated,
                &both(&a, "1.0.0", "2.0.0"),
            ),
            "--version 1.0.0 -> 2.0.0",
        )],
    )
    .await;
    let block = helm_update_ctx(&fakes, false, 14, AgePolicy::Block);
    check_helm_rows(
        &block,
        vec![with_reason(
            hrow("11", item1.clone(), Status::Skipped, &[]),
            "release age unknown (ghcr.io; pin.release-age-unknown = block)",
        )],
    )
    .await;
    let allow = helm_update_ctx(&fakes, false, 14, AgePolicy::Allow);
    check_helm_rows(
        &allow,
        vec![hrow(
            "12",
            item1,
            Status::Updated,
            &both(&a, "1.0.0", "1.2.0"),
        )],
    )
    .await;
}

/// §D rows 26–29, 42, 43: the registry's own text.
#[tokio::test]
async fn helm_unresolved_texts() {
    let fakes = start_fakes().await;
    let ctx = helm_ctx(&fakes);
    let rows = [
        (
            "26",
            "helm pull {H}/notachart --version 1.0.0",
            "not a helm chart: config media type application/vnd.oci.image.config.v1+json",
        ),
        (
            "27",
            "helm pull {H}/indexed --version 1.0.0",
            "not a helm chart: application/vnd.oci.image.index.v1+json",
        ),
        (
            "28",
            "helm pull {H}/missing --version 1.0.0",
            "org/charts/missing:1.0.0 not found",
        ),
        (
            "29",
            "helm pull {H}/nostable",
            "no stable version of org/charts/nostable in the tag list",
        ),
        (
            "43",
            "helm pull {H}/badheader --version 1.0.0",
            "manifest digest mismatch at /v2/org/charts/badheader/manifests/1.0.0",
        ),
    ];
    for (name, item, want) in rows {
        let text = script_item(&item.replace("{H}", HC));
        let got = resolve_helm(&ctx, &text).await;
        assert_eq!(got.len(), 1, "row {name}");
        assert_eq!(got[0].status, Status::Unresolved, "row {name}");
        assert_eq!(got[0].reason.as_deref(), Some(want), "row {name}");
        assert!(
            got[0].edits.is_empty() && got[0].new.is_none(),
            "row {name}"
        );
    }
    // 42: a manifest over limits.response-mib
    let big = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_bytes(vec![b' '; 1024 * 1024 + 1]),
        )
        .mount(&big)
        .await;
    let client = RegistryClient::new(
        Default::default(),
        [("ghcr.io".to_string(), big.uri())].into_iter().collect(),
    )
    .with_limits(pin_core::run::Limits {
        response_mib: 1,
        ..Default::default()
    });
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env()).with_oci(Ok(client));
    let got = resolve_helm(
        &ctx,
        &script_item(&format!("helm pull {HC}/app --version 1.0.0")),
    )
    .await;
    assert_eq!(got[0].status, Status::Unresolved);
    assert_eq!(
        got[0].reason.as_deref(),
        Some("manifest: response larger than 1 MiB (limits.response-mib)")
    );
}

/// n4: a digest-only ref is ok even with `--devel`; a tagless ref without a
/// digest is not.
#[tokio::test]
async fn helm_digest_only_with_devel_is_ok() {
    let fakes = start_fakes().await;
    let ctx = helm_ctx(&fakes);
    let ones = format!("sha256:{}", "1".repeat(64));
    let f = resolve_helm(
        &ctx,
        &script_item(&format!("helm pull --devel {HC}/lib@{ones}")),
    )
    .await;
    assert_eq!(f[0].status, Status::Ok);
    assert!(fakes.registry.received_requests().await.unwrap().is_empty());
}

/// Quotes of the old tokens are kept in both splices.
#[tokio::test]
async fn helm_quotes_kept() {
    let fakes = start_fakes().await;
    let a = format!("{HC}/app");
    let pin = helm_ctx(&fakes);
    let item = format!("helm install r \"{a}\" --version '1.0.0'");
    check_helm_rows(
        &pin,
        vec![hrow(
            "pin",
            item.clone(),
            Status::Pinned,
            &[(format!("\"{a}\""), format!("\"{a}@{}\"", d("1.0.0")))],
        )],
    )
    .await;
    let upd = helm_update_ctx(&fakes, false, 0, AgePolicy::Allow);
    check_helm_rows(
        &upd,
        vec![hrow(
            "update",
            item,
            Status::Updated,
            &[
                (format!("\"{a}\""), format!("\"{a}@{}\"", d("1.2.0"))),
                ("'1.0.0'".to_string(), "'1.2.0'".to_string()),
            ],
        )],
    )
    .await;
}

/// P7 / T22 for one text: every edit of every helm row lies in its tokens,
/// the edits are sorted, no row is `unsafe chart edit`, and the edited text
/// resolves to `ok` without edits. Returns the number of edited rows.
async fn assert_helm_edits_exact(ctx: &Ctx, tag: &str, text: &str) -> usize {
    let found = resolve_helm(ctx, text).await;
    let targets = pin_gitlab_ci::discover::discover(text).unwrap();
    let mut all = Vec::new();
    for (f, t) in found.iter().zip(&targets) {
        let PinTarget::HelmOci {
            start,
            end,
            version,
            ..
        } = t
        else {
            panic!("{t:?}");
        };
        let mut ranges = vec![(*start, *end)];
        ranges.extend(version.iter().filter_map(|v| v.span));
        for e in &f.edits {
            assert!(
                ranges.iter().any(|(s, en)| *s <= e.start && e.end <= *en),
                "{tag} {text:?}: edit {e:?} outside the tokens {ranges:?}"
            );
        }
        assert!(
            f.edits.windows(2).all(|w| w[0].end <= w[1].start),
            "{tag} {text:?}: unsorted"
        );
        // T22: the splice guards pass for every row
        assert_ne!(
            f.reason.as_deref(),
            Some("internal: unsafe chart edit"),
            "{tag} {text:?}"
        );
        all.extend(f.edits.clone());
    }
    if all.is_empty() {
        return 0;
    }
    let after = pin_core::edit::apply(text, &all);
    assert_ne!(after, text);
    for f in resolve_helm(ctx, &after).await {
        assert_eq!(
            f.status,
            Status::Ok,
            "{tag} {text:?}: second run {:?}",
            f.reason
        );
        assert!(f.edits.is_empty(), "{tag} {text:?}");
    }
    1
}

/// N5: the byte-exact edit check of `helm_edits_apply_byte_exact` also holds
/// for block, folded, CRLF, quoted and multi-line plain script items.
#[tokio::test]
async fn helm_edits_apply_byte_exact_in_every_style() {
    let fakes = start_fakes().await;
    let pin = helm_ctx(&fakes);
    let a = format!("{HC}/app");
    let texts = [
        format!("j:\n  script:\n    - |\n      helm pull {a} --version 1.0.0\n"),
        format!("j:\n  script:\n    - >\n      helm pull\n      {a} --version 1.0.0\n"),
        format!("j:\r\n  script:\r\n    - |\r\n      helm pull {a} --version 1.0.0\r\n"),
        format!("j:\n  script:\n    - 'helm pull {a} --version 1.0.0'\n"),
        format!("j:\n  script:\n    - \"helm pull {a}\"\n"),
        format!("j:\n  script:\n    - helm pull {a}   # note\n"),
        format!("j:\n  script:\n    - \"helm pull\n      {a}\"\n"),
        format!("j:\n  script:\n    - helm pull\n      {a}\n"),
    ];
    let mut edited = 0;
    for text in &texts {
        edited += assert_helm_edits_exact(&pin, "style", text).await;
    }
    assert!(edited >= 6, "only {edited} texts with edits");
}

/// P7: every edit lies inside the chart or `--version` token of its target,
/// the edits are sorted, and the result resolves to `ok` without edits.
#[tokio::test]
async fn helm_edits_apply_byte_exact() {
    let fakes = start_fakes().await;
    let a = format!("{HC}/app");
    let zero = format!("sha256:{}", "0".repeat(64));
    let pin = helm_ctx(&fakes);
    let upd = helm_update_ctx(&fakes, false, 0, AgePolicy::Allow);
    let major = helm_update_ctx(&fakes, true, 0, AgePolicy::Allow);
    let items = [
        format!("helm install r {a} --version 1.0.0"),
        format!("helm template d {a}:1.1.0"),
        format!("helm show values {a}"),
        format!("helm install r {a}:1.0.0@{zero}"),
        format!("helm pull {a} --version 1.1.1+build.5"),
        format!("helm pull --version 1.0.0 {a}"),
        format!("helm install r \"{a}\" --version '1.0.0'"),
        format!("helm install r {a} --version=\"1.0.0\" -n x"),
        format!("helm pull {HC}/lib --version 0.1.0 && helm pull {a}:1.0.0"),
    ];
    let mut with_edits = 0;
    for (ctx, tag) in [(&pin, "pin"), (&upd, "update"), (&major, "major")] {
        for item in &items {
            with_edits += assert_helm_edits_exact(ctx, tag, &script_item(item)).await;
        }
    }
    assert!(with_edits >= 20, "only {with_edits} rows with edits");
}

/// `(row, ctx, item, status, [(old, new)], (reason, notice))`.
type MovedRow<'a> = (
    &'a str,
    Ctx,
    &'a str,
    Status,
    &'a [(String, String)],
    Option<(String, Notice)>,
);

/// T23: §D rows 5, 47, 48 and 54 — the moved-tag verdicts reach the
/// finding (reason and notice); the moved reason replaces `--version {old}
/// -> {new}` on an `updated` row; a blocked move writes nothing.
#[tokio::test]
async fn helm_moved_rows() {
    let fakes = start_fakes().await;
    let a = format!("{HC}/app");
    let zero = format!("sha256:{}", "0".repeat(64));
    let head = format!(
        "tag moved: 1.0.0 was sha256:000000000000, now {}",
        short_id(&d("1.0.0"))
    );
    let block = format!(
        "{head} — possible supply-chain attack; verify it, then re-run with --accept-moved"
    );
    let blocking = |accept| {
        moved(MovedSpec {
            image_exact: MoveAction::Block,
            accept,
            ..MovedSpec::for_tests()
        })
    };
    let row5 = format!("helm install r {a}:1.0.0@{zero}");
    let row47 = format!("helm install r {a}@{zero} --version 1.0.0");
    let repin5 = [(
        format!("{a}:1.0.0@{zero}"),
        format!("{a}:1.0.0@{}", d("1.0.0")),
    )];
    let repin47 = [(format!("{a}@{zero}"), format!("{a}@{}", d("1.0.0")))];
    let bump47 = [
        (format!("{a}@{zero}"), format!("{a}@{}", d("1.2.0"))),
        ("1.0.0".to_string(), "1.2.0".to_string()),
    ];
    let warn = |src: &str| Some((format!("{head}; re-pinned ({src})"), Notice::Warn));
    let bumped = Some((format!("{head}; updated to 1.2.0"), Notice::Warn));
    let blocked = Some((block.clone(), Notice::Plain));
    let pin = || helm_ctx(&fakes);
    let upd = || helm_update_ctx(&fakes, false, 0, AgePolicy::Allow);
    let aged = || helm_update_ctx(&fakes, false, 14, AgePolicy::Block);
    let ie = "moved-tags.image-exact = warn";
    let cases: Vec<MovedRow> = vec![
        ("5", pin(), &row5, Status::Pinned, &repin5, warn(ie)),
        (
            "47",
            upd(),
            &row47,
            Status::Updated,
            &bump47,
            bumped.clone(),
        ),
        (
            "48 pin",
            pin().with_moved(blocking(false)),
            &row47,
            Status::Unresolved,
            &[],
            blocked.clone(),
        ),
        (
            "48 update",
            upd().with_moved(blocking(false)),
            &row47,
            Status::Unresolved,
            &[],
            blocked.clone(),
        ),
        (
            "48 pin --accept-moved",
            pin().with_moved(blocking(true)),
            &row47,
            Status::Pinned,
            &repin47,
            warn("--accept-moved"),
        ),
        (
            "48 update --accept-moved",
            upd().with_moved(blocking(true)),
            &row47,
            Status::Updated,
            &bump47,
            bumped.clone(),
        ),
        ("54", aged(), &row5, Status::Pinned, &repin5, warn(ie)),
        (
            "54 block",
            aged().with_moved(blocking(false)),
            &row5,
            Status::Unresolved,
            &[],
            blocked.clone(),
        ),
    ];
    for (name, ctx, item, status, edits, note) in cases {
        let text = script_item(item);
        let got = resolve_helm(&ctx, &text).await;
        assert_eq!(got.len(), 1, "row {name}");
        let f = &got[0];
        assert_eq!(f.status, status, "row {name}: {:?}", f.reason);
        let mut want: Vec<Splice> = edits
            .iter()
            .map(|(old, new)| splice_of(&text, old, new.clone()))
            .collect();
        want.sort_by_key(|s| s.start);
        assert_eq!(f.edits, want, "row {name}");
        let (reason, notice) = note.unwrap();
        assert_eq!(f.reason.as_deref(), Some(reason.as_str()), "row {name}");
        assert_eq!(f.notice, notice, "row {name}");
    }
}

/// T24: `helm-oci` is a compiled default-on kind and selects like the others.
#[test]
fn helm_kind_selects_targets() {
    let text = "j:\n  image: alpine:3.20\n  script:\n    - helm pull oci://ghcr.io/org/charts/app --version 1.0.0\n";
    let p = GitlabCi;
    let path = Path::new(".gitlab-ci.yml");
    let on = KindSet::defaults(&KINDS);
    assert_eq!(p.scan(path, text, &on).unwrap().len(), 2);
    let mut no_helm = KindSet::defaults(&KINDS);
    no_helm.set("helm-oci", false);
    let targets = p.scan(path, text, &no_helm).unwrap();
    assert_eq!(targets.len(), 1);
    assert!(
        !targets
            .iter()
            .any(|t| matches!(t, PinTarget::HelmOci { .. }))
    );
    let mut only_helm = KindSet::defaults(&KINDS);
    for k in KINDS.iter().filter(|k| k.id != "helm-oci") {
        only_helm.set(k.id, false);
    }
    let targets = p.scan(path, text, &only_helm).unwrap();
    assert_eq!(targets.len(), 1);
    assert!(matches!(targets[0], PinTarget::HelmOci { .. }));
}

/// VD56 / §D.2 G1–G3: each component and include row carries its class.
#[tokio::test]
async fn component_reason_classes() {
    use pin_core::policy::{BaseSettings, Policy, Rule, Settings, Style, Trust};
    use pin_core::report::ReasonClass;
    let fakes = start_fakes().await;
    // G-off: a catch-all `style = off` rule → off, no request.
    let off = Rule {
        what: None,
        where_: None,
        whose: None,
        set: Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        },
        key: (0, 0, 0, 0),
        label: "pin.rules[0] in repo".into(),
    };
    let base = BaseSettings {
        style: Style::Digest,
        update: pin_core::run::UpdatePolicy::for_tests(),
    };
    let off_ctx = component_ctx(&fakes).with_policy(Policy::new(
        base,
        vec![off],
        std::sync::Arc::new(Trust::default()),
    ));
    let f = resolve_one(&off_ctx, "component: gitlab.com/g/p/c@1.0.0\n").await;
    assert_eq!(f.status, Status::Skipped, "{:?}", f.reason);
    assert_eq!(f.reason_class, Some(ReasonClass::Off));

    // G2: a `$` in the include's ref → policy.
    let f = resolve_one(
        &component_ctx(&fakes),
        "include:\n  - project: g/p\n    ref: $CI_COMMIT_REF_NAME\n",
    )
    .await;
    assert_eq!(f.status, Status::Skipped, "{:?}", f.reason);
    assert_eq!(f.reason_class, Some(ReasonClass::Policy));

    // G2: a component whose reference does not parse → policy.
    let f = resolve_one(&component_ctx(&fakes), "component: gitlab.com/g/p/c\n").await;
    assert_eq!(f.reason.as_deref(), Some("unparseable reference"));
    assert_eq!(f.reason_class, Some(ReasonClass::Policy));

    // G1: a tag that does not exist (404) → error.
    let f = resolve_one(
        &component_ctx(&fakes),
        &format!("component: gitlab.com/g/missing/c@{SHA0}  # 1.0.0\n"),
    )
    .await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert_eq!(f.reason_class, Some(ReasonClass::Error));

    // G1: `--update` with a failing tag list → error (`tag list: …`).
    let f = resolve_one(
        &update_ctx(&fakes, false),
        "component: gitlab.com/g/broken/c@1.0.0\n",
    )
    .await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert_eq!(f.reason_class, Some(ReasonClass::Error));

    // G1 (PT-V14): a blocked moved exact tag → moved.
    let f = resolve_one(&update_ctx(&fakes, false), &moved_component()).await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert_eq!(f.reason_class, Some(ReasonClass::Moved));

    // G2: the release age blocks the bump → policy.
    let f = resolve_one(
        &age_ctx(&fakes, 14, AgePolicy::Block, "gitlab.com"),
        "component: gitlab.com/g/light/c@1.0.0\n",
    )
    .await;
    assert_eq!(f.status, Status::Skipped, "{:?}", f.reason);
    assert_eq!(f.reason_class, Some(ReasonClass::Policy));

    // G3: a host the allow-list does not enable → trust (D219).
    let f = resolve_one(
        &component_ctx(&fakes),
        "component: example.org/g/p/c@1.0.0\n",
    )
    .await;
    assert_eq!(f.reason.as_deref(), Some("host not enabled: example.org"));
    assert_eq!(f.reason_class, Some(ReasonClass::Trust));

    // G1 + D45: an anonymous non-primary host's failed tag lookup keeps the
    // D45 text and class trust.
    let mut env = pin_core::run::ResolverEnv::default();
    env.gitlab.primary = "gitlab.com".into();
    env.gitlab.hosts = std::collections::BTreeSet::from(["other.example".to_string()]);
    env.base_urls
        .gitlab
        .insert("other.example".into(), fakes.gitlab.uri());
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, env);
    let f = resolve_one(&ctx, "component: other.example/g/missing/c@9.9.9\n").await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert!(
        f.reason
            .as_deref()
            .is_some_and(|r| r.starts_with("other.example: not trusted for credentials")),
        "{:?}",
        f.reason
    );
    assert_eq!(f.reason_class, Some(ReasonClass::Trust));

    // G1: a failing release list under `--update` + release age → error.
    let ctx = dates_ctx(&fakes, 14, AgePolicy::Allow, true, Undated::Unknown, true);
    let f = resolve_one(&ctx, "component: gitlab.com/g/brokenrel/c@1.0.0\n").await;
    assert_eq!(f.status, Status::Unresolved, "{:?}", f.reason);
    assert!(
        f.reason
            .as_deref()
            .is_some_and(|r| r.starts_with("releases: ")),
        "{:?}",
        f.reason
    );
    assert_eq!(f.reason_class, Some(ReasonClass::Error));
}

/// PT-V4 (D232, D234): the `policy` line names the file as the report shows
/// it (the display path), never the absolute path that was read.
#[tokio::test]
async fn policy_line_uses_display() {
    let fakes = start_fakes().await;
    let dir = std::env::current_dir()
        .unwrap()
        .join(format!(".tmp/plugin-policy-line-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".gitlab-ci.yml");
    std::fs::write(&path, "image: alpine:3.20\n").unwrap();
    let lines: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let sink = std::sync::Arc::clone(&lines);
    let mut res = env();
    res.net.trace = pin_core::net::Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
    let ctx = Ctx::new(pin_core::run::UpdatePolicy::for_tests(), 0, res)
        .with_oci(Ok(registry_client(&fakes)));
    let opts = RunOptions {
        dry_run: true,
        check: false,
        concurrency: 4,
    };
    let rows = pin_file(
        &GitlabCi,
        &ctx,
        &path,
        ".gitlab-ci.yml",
        &KindSet::defaults(&KINDS).into(),
        &opts,
    )
    .await
    .unwrap();
    assert_eq!(rows.len(), 1);
    let lines = lines.lock().unwrap().clone();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("policy .gitlab-ci.yml:1 gitlab-ci:image ")),
        "{lines:?}"
    );
    let abs = dir.display().to_string();
    assert!(lines.iter().all(|l| !l.contains(&abs)), "{lines:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- resolve-anyway hooks (D414, D422; V §5.9, VD68) ----

/// A project with a primary GitLab host and an origin, so computed hosts
/// and namespaces compose.
fn anyway_env() -> pin_core::plugin::ProjectEnv {
    pin_core::plugin::ProjectEnv {
        gitlab_primary: "gitlab.example.com".to_string(),
        gitlab_explicit: true,
        gitlab_hosts: vec!["gitlab.example.com".to_string()],
        origin: Some(pin_core::git::Remote {
            host: "gitlab.example.com".into(),
            port: None,
            path: "Group/Proj".into(),
        }),
        ..Default::default()
    }
}

/// `pin_tag` of the parse of the first use of the run file `text`.
fn pin_tag_of(text: &str) -> Option<String> {
    first_parse(text, |parsed| GitlabCi.pin_tag(parsed))
}

/// `f` of the parse of the first use of the run file `text`.
fn first_parse<R>(text: &str, f: impl Fn(&<GitlabCi as Plugin>::Parsed) -> R) -> R {
    let files = pin_core::files::MemFiles::new().run(".gitlab-ci.yml", text);
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let model = GitlabCi
        .project(&files, &anyway_env(), &sel)
        .expect("a model");
    let u = &model.uses[0];
    let composed = u.value.as_ref().expect("a composed value").text();
    let parsed = GitlabCi
        .parse_use(u, &composed, &anyway_env())
        .expect("parses");
    f(&parsed)
}

/// T24b (S62 on a flow line; D420, §L L13): only an image or service reads
/// its tag in the comment ending its line; components and includes keep
/// the comment right after the token.
#[test]
fn recorded_on_line_images_only() {
    let on_line = |text: &str| first_parse(text, |parsed| GitlabCi.recorded_on_line(parsed));
    let digest = format!("sha256:{}", "1".repeat(64));
    let vars = "variables:\n  TAG: \"3.20\"\n";
    let image = format!("{vars}a:\n  services: [r.example.com/api:$TAG@{digest}, b]  # 3.20\n");
    assert!(on_line(&image));
    assert!(on_line(&format!("{vars}a:\n  image: alpine:$TAG\n")));
    let include = "include: [{project: $CI_PROJECT_NAMESPACE/p, ref: v1, file: a.yml}]  # v1\n";
    assert!(!on_line(include));
    let component = "include: [{component: $CI_SERVER_FQDN/g/p/c@1.0}]  # 1.0\n";
    assert!(!on_line(component));
}

/// V §5.9: a use-site digest pins only an image or service without a
/// digest; its tag is the composed one, `latest` when untagged.
#[test]
fn pin_tag_image_without_digest() {
    let vars = "variables:\n  TAG: \"3.20\"\n  IMG: alpine\n";
    let digest = format!("sha256:{}", "1".repeat(64));
    let cases = [
        (format!("{vars}a:\n  image: alpine:$TAG\n"), Some("3.20")),
        (format!("{vars}a:\n  services: [reg.example.com/api:$TAG]\n"), Some("3.20")),
        (format!("{vars}a:\n  image: $IMG\n"), Some("latest")),
        (format!("{vars}a:\n  image: alpine:$TAG@{digest}\n"), None),
        (
            "include:\n  - project: $CI_PROJECT_NAMESPACE/shared\n    ref: v1.2.3\n    file: ci.yml\n"
                .to_string(),
            None,
        ),
        (
            "include:\n  - component: $CI_SERVER_FQDN/g/p/name@1.2.0\n".to_string(),
            None,
        ),
    ];
    for (text, want) in cases {
        assert_eq!(pin_tag_of(&text).as_deref(), want, "{text}");
    }
}

/// VD68: `$NAME` and `${NAME}` in text order, deduped; `$$` is a literal
/// `$`, so `$$C` names nothing.
#[test]
fn names_in_dollar_forms() {
    let names = |text: &str| GitlabCi.names_in(text);
    assert_eq!(names("$A"), ["A"]);
    assert_eq!(names("${B}"), ["B"]);
    assert_eq!(names("$$C"), Vec::<String>::new());
    assert_eq!(names("$A$A"), ["A"]);
    assert_eq!(names("reg/$B:${A}-$$C$B"), ["B", "A"]);
    assert_eq!(names("no names"), Vec::<String>::new());
}
