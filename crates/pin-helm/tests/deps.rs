//! The dependencies of a chart through `DynPlugin::plan` (M8b): a fake
//! classic repository behind `Ctx` (D38).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use pin_core::edit::{Splice, apply};
use pin_core::oci::RegistryClient;
use pin_core::plugin::{DynPlugin, Finding, KindSet, Plugin, Selection};
use pin_core::policy::{
    BaseSettings, Policy, RegistryPrefix, Rule, Settings, Style, Trust, What, Whose,
};
use pin_core::report::{ReasonClass, Report, Status};
use pin_core::run::{AgePolicy, BasicAuth, Ctx, ResolverEnv, RunOptions, UpdatePolicy, pin_file};
use pin_core::ver::semver::Constraint;
use pin_helm::{CHART_DEPENDENCY, Helm, KINDS};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Out of order, as an index may be.
const REDIS: [&str; 5] = ["1.2.5", "2.0.0", "1.3.0-rc.1", "1.2.7", "1.9.0"];

/// A chart whose newest version is younger than two weeks at [`NOW`], and one
/// whose newest version has no date.
const AGED: &str = "  young:
  - {name: young, version: 1.2.5, urls: [a], created: 2024-01-01T00:00:00Z}
  - {name: young, version: 1.2.6, urls: [a], created: 2024-02-01T00:00:00Z}
  - {name: young, version: 1.2.7, urls: [a], created: 2024-06-01T00:00:00Z}
  undated:
  - {name: undated, version: 1.2.6, urls: [a], created: 2024-02-01T00:00:00Z}
  - {name: undated, version: 1.2.7, urls: [a]}
";

/// 2024-06-05.
const NOW: i64 = 1_717_545_600;

/// The `index.yaml` of a repository with these charts.
fn index(charts: &[(&str, &[&str])]) -> String {
    let entries = charts.iter().map(|(name, versions)| {
        let items = versions
            .iter()
            .map(|v| format!("  - {{name: {name}, version: \"{v}\", urls: [a]}}\n"));
        format!("  {name}:\n{}", items.collect::<String>())
    });
    format!("apiVersion: v1\nentries:\n{}", entries.collect::<String>())
}

/// The repository `https://r/x`, and the registry `h.example` with the chart
/// `p/redis`; every other path answers 404.
struct Repo {
    server: MockServer,
}

impl Repo {
    async fn start() -> Self {
        let server = MockServer::start().await;
        let charts = index(&[("redis", &REDIS), ("odd", &["1.1.0", "1.2"])]) + AGED;
        for (at, body) in [
            ("/x/index.yaml", charts),
            ("/bad/index.yaml", "a: [".into()),
        ] {
            Mock::given(path(at))
                .respond_with(ResponseTemplate::new(200).set_body_string(body))
                .mount(&server)
                .await;
        }
        let tags = [&REDIS[..], &["latest", "v1.2.9", "1.2"]].concat();
        Mock::given(path("/v2/p/redis/tags/list"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tags": tags })),
            )
            .mount(&server)
            .await;
        Self { server }
    }

    fn env(&self) -> ResolverEnv {
        let mut env = ResolverEnv::default();
        env.base_urls.helm.insert("r".into(), self.server.uri());
        env
    }

    fn ctx(&self, update: UpdatePolicy) -> Ctx {
        let hosts = HashMap::from([("h.example".to_string(), self.server.uri())]);
        let client = RegistryClient::new(Default::default(), hosts);
        Ctx::new(update, NOW, self.env()).with_oci(Ok(client))
    }

    async fn plan(&self, text: &str) -> Vec<Finding> {
        plan(&self.ctx(UpdatePolicy::for_tests()), text).await
    }

    async fn requests(&self) -> usize {
        self.server.received_requests().await.unwrap().len()
    }
}

fn selection() -> Selection {
    Selection {
        aliases: BTreeMap::from([("stable".into(), "https://r/x".into())]),
        ..KindSet::defaults(&KINDS).into()
    }
}

/// The findings of `text` as `Chart.yaml`.
async fn plan(ctx: &Ctx, text: &str) -> Vec<Finding> {
    (Helm
        .plan(ctx, Path::new("Chart.yaml"), text, &selection(), 4)
        .await)
        .expect("it parses")
}

/// A Chart.yaml whose only dependency is redis from `https://r/x`.
fn redis(version: &str) -> String {
    dependency(&format!(
        "name: redis\nversion: {version}\nrepository: https://r/x"
    ))
}

fn dependency(item: &str) -> String {
    format!("dependencies:\n- {}\n", item.replace('\n', "\n  "))
}

/// `helm:chart-dependency` is off.
fn off() -> Policy {
    off_for(None, Trust::default())
}

/// `helm:chart-dependency` is off for `whose`, judged by `trust`.
fn off_for(whose: Option<Whose>, trust: Trust) -> Policy {
    let rule = Rule {
        what: Some(What::parse("helm:chart-dependency").unwrap()),
        where_: None,
        whose,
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
    Policy::new(base, vec![rule], Arc::new(trust))
}

/// D744: a `whose` rule sees where a dependency comes from.
#[tokio::test]
async fn a_whose_rule_sees_the_chart_of_a_dependency() {
    let repo = Repo::start().await;
    for (entry, text, status) in [
        ("r/x/redis", redis("~1.2"), Status::Skipped),
        ("r/y", redis("~1.2"), Status::Pinned),
        ("h.example/p", oci("~1.2"), Status::Skipped),
        ("h.example/q", oci("~1.2"), Status::Pinned),
    ] {
        let trust = Trust {
            registries: vec![RegistryPrefix::parse_entry(entry).unwrap()],
            ..Trust::default()
        };
        let policy = off_for(Some(Whose::Own), trust);
        let ctx = repo.ctx(UpdatePolicy::for_tests()).with_policy(policy);
        let found = plan(&ctx, &text).await;
        assert_eq!(found[0].status, status, "{entry}: {found:?}");
    }
}

/// B5, B11, B16, B22, B27, B35: what is known without the repository.
#[tokio::test]
async fn deps_rows_make_no_request() {
    let repo = Repo::start().await;
    let exact = "https://r/x/redis:";
    for version in ["1.2.7", "v1.2.7", "\"=1.2.7\"", "1.2.7-rc.1+b # note"] {
        let found = repo.plan(&redis(version)).await;
        let [f] = &found[..] else { panic!("{found:?}") };
        let token = version.trim_end_matches(" # note");
        assert_eq!((f.kind, f.line), (CHART_DEPENDENCY, 2));
        assert_eq!(f.reference, format!("{exact}{}", token.trim_matches('"')));
        assert_eq!((f.old.as_str(), &f.new), (token, &None));
        assert_eq!(
            (f.status, &f.reason, f.reason_class),
            (Status::Ok, &None, None)
        );
        assert!(f.edits.is_empty() && f.follow_up.is_none(), "{f:?}");
    }
    for (item, reason) in [
        ("name: redis\nversion: ~1.2", "local chart"),
        (
            "name: redis\nversion: \"{{ .v }}\"\nrepository: https://r/x",
            "templated",
        ),
        ("version: ~1.2\nrepository: https://r/x", "no name"),
        (
            "name: redis\nversion: 1.10\nrepository: https://r/x",
            "unquoted number; quote the version",
        ),
    ] {
        let found = repo.plan(&dependency(item)).await;
        let [f] = &found[..] else { panic!("{found:?}") };
        assert_eq!(f.kind, CHART_DEPENDENCY);
        assert_eq!(f.status, Status::Skipped, "{item}");
        assert_eq!(f.reason.as_deref(), Some(reason), "{item}");
        assert_eq!(f.reason_class, Some(ReasonClass::Policy), "{item}");
        assert!(f.new.is_none() && f.edits.is_empty(), "{f:?}");
    }
    for version in ["~1.2", "1.2.7"] {
        let ctx = repo.ctx(UpdatePolicy::for_tests()).with_policy(off());
        let found = plan(&ctx, &redis(version)).await;
        let [f] = &found[..] else { panic!("{found:?}") };
        assert_eq!(f.status, Status::Skipped, "{version}");
        assert_eq!(
            f.reason.as_deref(),
            Some("pinning off by pin.rules[0] in repo")
        );
        assert_eq!(f.reason_class, Some(ReasonClass::Off));
    }
    assert_eq!(repo.requests().await, 0);
}

fn edited(text: &str, found: &[Finding]) -> String {
    let edits: Vec<Splice> = found.iter().flat_map(|f| f.edits.clone()).collect();
    apply(text, &edits)
}

/// B1–B4, B8, B36: a range becomes the version Helm takes for it, and the
/// comment keeps the range.
#[tokio::test]
async fn a_range_is_pinned() {
    let repo = Repo::start().await;
    for (written, pinned) in [
        ("~1.2", "1.2.7  # ~1.2"),
        ("\"~1.2\"", "\"1.2.7\"  # ~1.2"),
        ("'~1.2'", "'1.2.7'  # ~1.2"),
        ("1.2", "1.2.7  # 1.2"),
        ("1", "1.9.0  # 1"),
        ("\"*\"", "\"2.0.0\"  # *"),
        ("\">=1 <2\"", "\"1.9.0\"  # >=1 <2"),
        ("1.x", "1.9.0  # 1.x"),
        ("^1 || ^3", "1.9.0  # ^1 || ^3"),
        ("1.2 - 1.4", "1.2.7  # 1.2 - 1.4"),
        ("\">=1.3.0-0 <1.4.0\"", "\"1.3.0-rc.1\"  # >=1.3.0-0 <1.4.0"),
    ] {
        let text = redis(written);
        let found = repo.plan(&text).await;
        let [f] = &found[..] else { panic!("{found:?}") };
        assert_eq!((f.status, &f.reason), (Status::Pinned, &None), "{written}");
        assert_eq!(edited(&text, &found), redis(pinned), "{written}");
        let (new, range) = pinned.split_once("  # ").unwrap();
        assert_eq!((f.old.as_str(), f.new.as_deref()), (written, Some(new)));
        assert_eq!(f.reference, format!("https://r/x/redis:{range}"));
        assert!(
            Constraint::parse(new.trim_matches(['"', '\'']))
                .unwrap()
                .is_exact()
        );
    }
}

/// B14, B38, and a file with Windows line ends or without a last one.
#[tokio::test]
async fn a_range_is_pinned_wherever_it_is_written() {
    let repo = Repo::start().await;
    for (text, want) in [
        (
            "dependencies:\n- {name: redis, version: ~1.2, repository: https://r/x}\nx: 1\n",
            "dependencies:\n- {name: redis, version: 1.2.7, repository: https://r/x}  # ~1.2\nx: 1\n",
        ),
        (
            "dependencies:\r\n- name: redis\r\n  version: ~1.2\r\n  repository: \"@stable\"\r\n",
            "dependencies:\r\n- name: redis\r\n  version: 1.2.7  # ~1.2\r\n  repository: \"@stable\"\r\n",
        ),
        (
            "dependencies:\n- name: redis\n  repository: alias:stable\n  version: ~1.2",
            "dependencies:\n- name: redis\n  repository: alias:stable\n  version: 1.2.7  # ~1.2",
        ),
    ] {
        let found = repo.plan(text).await;
        assert_eq!(edited(text, &found), want);
        assert_eq!(found[0].reference, "https://r/x/redis:~1.2");
    }
}

/// A Chart.yaml whose only dependency is redis from `oci://h.example/p`.
fn oci(version: &str) -> String {
    redis(version).replace("https://r/x", "oci://h.example/p")
}

/// B6; no manifest request, because no digest is written (H1).
#[tokio::test]
async fn oci_dependency_requests_only_the_tag_list() {
    let repo = Repo::start().await;
    for (written, pinned) in [
        ("~1.2", "1.2.7  # ~1.2"),
        ("\"^1.2\"", "\"1.9.0\"  # ^1.2"),
        ("1.x", "1.9.0  # 1.x"),
    ] {
        let found = repo.plan(&oci(written)).await;
        assert_eq!(found[0].status, Status::Pinned, "{found:?}");
        assert_eq!(edited(&oci(written), &found), oci(pinned), "{written}");
    }
    let found = repo.plan(&oci("~1.2")).await;
    assert_eq!(found[0].reference, "oci://h.example/p/redis:~1.2");
    let requests = repo.server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 4);
    for r in &requests {
        assert_eq!(r.url.path(), "/v2/p/redis/tags/list");
    }
}

#[tokio::test]
async fn an_unresolved_oci_range_has_a_reason() {
    let repo = Repo::start().await;
    for (text, reason) in [
        (oci("~9"), "no version of redis matches ~9"),
        (
            oci("~1.2").replace("name: redis", "name: other"),
            "tag list: ",
        ),
    ] {
        let found = repo.plan(&text).await;
        let [f] = &found[..] else { panic!("{found:?}") };
        assert_eq!((f.status, f.edits.len()), (Status::Unresolved, 0), "{f:?}");
        assert!(f.reason.as_deref().unwrap().starts_with(reason), "{f:?}");
    }
}

/// Helm reads no version from a text with blanks around it, but a range.
#[tokio::test]
async fn an_oci_version_between_blanks_is_a_range() {
    let repo = Repo::start().await;
    let found = repo.plan(&oci("\" 1.2 \"")).await;
    assert_eq!(found[0].new.as_deref(), Some("\"1.2.7\""), "{found:?}");
}

/// B7: Helm takes such a version as the tag, without a list.
#[tokio::test]
async fn oci_version_with_missing_parts_is_exact() {
    let repo = Repo::start().await;
    for version in ["1.2", "1", "v1.2", "1.2.7", "\"=1.2.7\""] {
        let found = repo.plan(&oci(version)).await;
        assert_eq!(
            (found[0].status, found[0].edits.len()),
            (Status::Ok, 0),
            "{found:?}"
        );
    }
    assert_eq!(repo.requests().await, 0);
}

#[tokio::test]
async fn oci_name_with_tag_is_unparseable() {
    let repo = Repo::start().await;
    let text = oci("~1.2").replace("name: redis", "name: \"app:1.0\"");
    let found = repo.plan(&text).await;
    assert_eq!(found[0].status, Status::Skipped);
    assert_eq!(found[0].reason.as_deref(), Some("unparseable reference"));
    assert_eq!(repo.requests().await, 0);
}

/// B9, B10, B26, B32, B36: the reason of a range that has no version, next to
/// a dependency that is pinned all the same.
#[tokio::test]
async fn an_unresolved_range_does_not_stop_the_others() {
    let repo = Repo::start().await;
    for (name, version, url, reason) in [
        (
            "redis",
            "~9",
            "https://r/x",
            "no version of redis matches ~9",
        ),
        (
            "redis",
            "\"1.10\"",
            "https://r/x",
            "no version of redis matches 1.10",
        ),
        (
            "other",
            "~1.2",
            "https://r/x",
            "chart other not in index.yaml",
        ),
        ("odd", "~1", "https://r/x", "index version is not N.N.N"),
        (
            "redis",
            "~1.2",
            "https://r/none",
            "index.yaml: 404 Not Found",
        ),
        ("redis", "~1.2", "https://r/bad", "index.yaml: "),
    ] {
        let bad = format!("name: {name}\nversion: {version}\nrepository: {url}");
        let text = format!(
            "{}{}",
            dependency(&bad),
            redis("~1.2").trim_start_matches("dependencies:\n")
        );
        let found = repo.plan(&text).await;
        let [f, good] = &found[..] else {
            panic!("{found:?}")
        };
        assert_eq!(f.status, Status::Unresolved, "{bad}");
        assert!(f.reason.as_deref().unwrap().starts_with(reason), "{f:?}");
        assert_eq!(f.reason_class, Some(ReasonClass::Error));
        assert!(f.edits.is_empty() && f.new.is_none(), "{f:?}");
        assert_eq!(good.status, Status::Pinned, "{bad}");
    }
}

/// B23: what the client refuses, without a request.
#[tokio::test]
async fn credentials_are_not_sent_over_http() {
    let repo = Repo::start().await;
    let mut env = repo.env();
    let auth = BasicAuth {
        user: "u".into(),
        password: "p".into(),
    };
    env.helm_repos.insert("r".into(), Some(auth));
    let ctx = Ctx::new(UpdatePolicy::for_tests(), 0, env);
    let found = plan(&ctx, &redis("~1.2").replace("https:", "http:")).await;
    assert_eq!(found[0].status, Status::Unresolved);
    assert_eq!(
        found[0].reason.as_deref(),
        Some("http repository with a credential binding: credentials are never sent over http")
    );
    assert_eq!(repo.requests().await, 0);
}

#[tokio::test]
async fn second_run_is_ok_without_request() {
    let repo = Repo::start().await;
    let text = redis("\">=1 <2\"");
    let once = edited(&text, &repo.plan(&text).await);
    let requests = repo.requests().await;
    assert_eq!(requests, 1);
    let found = repo.plan(&once).await;
    assert_eq!((found[0].status, found[0].edits.len()), (Status::Ok, 0));
    assert_eq!(repo.requests().await, requests);
}

fn update() -> UpdatePolicy {
    UpdatePolicy {
        enabled: true,
        ..UpdatePolicy::for_tests()
    }
}

/// B24: inside the recorded range, else inside the major version; the
/// comment stays.
#[tokio::test]
async fn update_table() {
    let repo = Repo::start().await;
    let major = UpdatePolicy {
        allow_major: true,
        ..update()
    };
    let (minor, ok) = (update(), Status::Ok);
    for (policy, written, status, after) in [
        (&minor, "1.2.5  # ~1.2", Status::Updated, "1.2.7  # ~1.2"),
        (&major, "1.2.5  # ~1.2", Status::Updated, "1.2.7  # ~1.2"),
        (&minor, "1.2.7  # ~1.2", ok, "1.2.7  # ~1.2"),
        (&minor, "1.2.5", Status::Updated, "1.9.0"),
        (&minor, "\"=1.2.5\"", Status::Updated, "\"1.9.0\""),
        (&minor, "v1.2.5", Status::Updated, "1.9.0"),
        (&major, "1.2.5", Status::Updated, "2.0.0"),
        (&minor, "1.9.0  # ~1.2", ok, "1.9.0  # ~1.2"),
        (&minor, "2.0.0", ok, "2.0.0"),
        (&minor, "3.0.0", ok, "3.0.0"),
        (&minor, "~1.2", Status::Pinned, "1.2.7  # ~1.2"),
        (&minor, "1.2.5  # note", Status::Updated, "1.9.0  # note"),
        (
            &minor,
            "1.2.5 # a # ~1.2",
            Status::Updated,
            "1.9.0 # a # ~1.2",
        ),
    ] {
        for text in [redis, oci] {
            let found = plan(&repo.ctx(policy.clone()), &text(written)).await;
            let [f] = &found[..] else { panic!("{found:?}") };
            assert_eq!((f.status, &f.reason), (status, &None), "{written}: {f:?}");
            assert_eq!(edited(&text(written), &found), text(after), "{written}");
            let token = |v: &str| v.split(" #").next().unwrap().trim_end().to_string();
            assert_eq!(f.old, token(written));
            assert_eq!(f.new, (status != ok).then(|| token(after)));
        }
    }
    // the version of the repository is no version Helm would keep
    let text = redis("1.1.0").replace("name: redis", "name: odd");
    let found = plan(&repo.ctx(update()), &text).await;
    assert_eq!(found[0].status, Status::Unresolved);
    assert_eq!(
        found[0].reason.as_deref(),
        Some("index version is not N.N.N")
    );
}

/// B25; a first pin has no age guard (D735).
#[tokio::test]
async fn update_age_table() {
    let repo = Repo::start().await;
    let unknown =
        |host: &str| format!("release age unknown ({host}; pin.release-age-unknown = block)");
    let named =
        |name: &str, version: &str| redis(version).replace("name: redis", &format!("name: {name}"));
    let young = "release age: no candidate ≥ 14d".to_string();
    use AgePolicy::{Allow, Block};
    for (text, unknown_age, want) in [
        (named("young", "1.2.5"), Block, Ok("1.2.6")),
        (named("young", "1.2.6"), Block, Err(young.clone())),
        (named("young", "1.2.6 # ~1.2"), Allow, Err(young)),
        (named("undated", "1.2.5"), Block, Ok("1.2.6")),
        (named("undated", "1.2.5"), Allow, Ok("1.2.7")),
        (named("undated", "1.2.6"), Block, Err(unknown("r"))),
        (oci("1.2.5"), Block, Err(unknown("h.example"))),
        (oci("1.2.5"), Allow, Ok("1.9.0")),
        (named("young", "~1.2"), Block, Ok("1.2.7")),
    ] {
        let policy = UpdatePolicy {
            min_age_days: 14,
            unknown_age,
            ..update()
        };
        let found = plan(&repo.ctx(policy), &text).await;
        let [f] = &found[..] else { panic!("{found:?}") };
        match want {
            Ok(version) => assert_eq!(f.new.as_deref(), Some(version), "{f:?}"),
            Err(reason) => {
                assert_eq!(f.status, Status::Skipped, "{f:?}");
                assert_eq!(f.reason.as_deref(), Some(reason.as_str()));
                assert_eq!(f.reason_class, Some(ReasonClass::Policy));
                assert!(f.edits.is_empty(), "{f:?}");
            }
        }
    }
}

/// The follow-up of each finding of `text`, shown as `display`.
async fn follow_ups(repo: &Repo, display: &str, text: &str) -> Vec<Option<String>> {
    let (ctx, sel) = (repo.ctx(update()), selection());
    let found = Helm.plan_shown(&ctx, Path::new("Chart.yaml"), display, text, &sel, 4);
    let found = found.await.expect("it parses");
    found.into_iter().map(|f| f.follow_up).collect()
}

/// Helm rejects a `Chart.lock` that is older than the dependencies.
#[tokio::test]
async fn follow_up_names_the_chart_directory() {
    let repo = Repo::start().await;
    let with = |versions: &[&str]| {
        let items = versions.iter().map(|v| redis(v));
        let items: String = items.map(|t| t.replace("dependencies:\n", "")).collect();
        format!("dependencies:\n{items}")
    };
    for (display, want) in [
        ("charts/app/Chart.yaml", "helm dependency update charts/app"),
        ("Chart.yaml", "helm dependency update ."),
        ("./Chart.yaml", "helm dependency update ."),
        ("/c/requirements.yaml", "helm dependency update /c"),
        ("/Chart.yaml", "helm dependency update /"),
    ] {
        // pinned, updated, current, unresolved, skipped
        let text = with(&["~1.2", "1.2.5", "1.9.0", "~9", "foo"]);
        let want = Some(want.to_string());
        assert_eq!(
            follow_ups(&repo, display, &text).await,
            [want.clone(), want, None, None, None],
            "{display}"
        );
    }

    // one line for the file
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("deps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Chart.yaml");
    std::fs::write(&file, with(&["~1.2", "^1"])).unwrap();
    let options = RunOptions {
        dry_run: false,
        check: false,
        concurrency: 4,
    };
    let (ctx, sel) = (repo.ctx(UpdatePolicy::for_tests()), selection());
    let rows = pin_file(&Helm, &ctx, &file, "a/Chart.yaml", &sel, &options).await;
    let after = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(after, with(&["1.2.7  # ~1.2", "1.9.0  # ^1"]));
    let report = Report::assemble(rows.unwrap(), &["helm"], Vec::new());
    assert_eq!(report.follow_ups, ["helm dependency update a"]);
}

/// The names of directories are not trusted, and people paste the command.
#[tokio::test]
async fn follow_up_quotes_the_directory() {
    let repo = Repo::start().await;
    for (dir, quoted) in [
        ("a.b_c/@d+e-f", "a.b_c/@d+e-f"),
        ("a b", "'a b'"),
        ("x;rm -rf ~", "'x;rm -rf ~'"),
        ("it's", r"'it'\''s'"),
        ("$(id)", "'$(id)'"),
        ("a\nb", "'a\nb'"),
        ("~", "'~'"),
        ("ä", "'ä'"),
        ("-x", "./-x"),
        ("-x y", "'./-x y'"),
        ("a/-x", "a/-x"),
    ] {
        let found = follow_ups(&repo, &format!("{dir}/Chart.yaml"), &redis("~1.2")).await;
        let want = format!("helm dependency update {quoted}");
        assert_eq!(found, [Some(want)], "{dir}");
    }
}

/// The name of a file says what is looked for in it (D727).
#[tokio::test]
async fn the_file_name_selects_the_kind() {
    let text = format!("image: nginx:1.25\n{}", redis("1.2.7"));
    let kinds = |path: &str, sel: &Selection| -> Vec<&'static str> {
        let targets = Helm.scan_selected(Path::new(path), &text, sel).unwrap();
        (targets.iter())
            .map(|t| match t {
                pin_helm::HelmTarget::Values(_) => "image",
                pin_helm::HelmTarget::Dep(_) => "dependency",
            })
            .collect()
    };
    let on = selection();
    assert_eq!(kinds("a/Chart.yaml", &on), ["dependency"]);
    assert_eq!(kinds("requirements.yaml", &on), ["dependency"]);
    assert_eq!(kinds("values.yaml", &on), ["image"]);
    let mut off = selection();
    off.kinds.set(CHART_DEPENDENCY, false);
    assert_eq!(kinds("a/Chart.yaml", &off), [""; 0]);
    assert_eq!(kinds("values.yaml", &off), ["image"]);

    let target = &Helm
        .scan_selected(Path::new("Chart.yaml"), &text, &on)
        .unwrap()[0];
    assert_eq!(
        Helm.ignore_key(target).as_deref(),
        Some("https://r/x/redis:1.2.7")
    );
}
