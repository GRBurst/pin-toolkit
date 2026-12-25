//! The dependencies of a chart through `DynPlugin::plan` (M8b): a fake
//! classic repository behind `Ctx` (D38).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use pin_core::plugin::{DynPlugin, Finding, KindSet, Plugin, Selection};
use pin_core::policy::{BaseSettings, Policy, Rule, Settings, Style, Trust, What};
use pin_core::report::{ReasonClass, Status};
use pin_core::run::{Ctx, ResolverEnv, UpdatePolicy};
use pin_helm::{CHART_DEPENDENCY, Helm, KINDS};
use wiremock::MockServer;

/// The repository `https://r/x`.
struct Repo {
    server: MockServer,
}

impl Repo {
    async fn start() -> Self {
        let server = MockServer::start().await;
        Self { server }
    }

    fn env(&self) -> ResolverEnv {
        let mut env = ResolverEnv::default();
        env.base_urls.helm.insert("r".into(), self.server.uri());
        env
    }

    fn ctx(&self, update: UpdatePolicy) -> Ctx {
        Ctx::new(update, 0, self.env())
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
    let rule = Rule {
        what: Some(What::parse("helm:chart-dependency").unwrap()),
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
    Policy::new(base, vec![rule], Arc::new(Trust::default()))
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
