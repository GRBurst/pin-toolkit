//! Properties of every `deps-*.yaml` fixture (§Properties of the M8b plan),
//! read from the files before and after a run, not from what the plugin
//! says; and the snapshots of these files and their rows.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use pin_core::oci::RegistryClient;
use pin_core::plugin::{KindSet, Selection};
use pin_core::report::{Report, Row, Status};
use pin_core::run::{Ctx, ResolverEnv, RunOptions, UpdatePolicy, pin_file};
use pin_core::ver::semver::{Constraint, Version};
use pin_core::yaml::{self, Node, PathSeg, ScalarRef, ScanOpts};
use pin_helm::{Helm, KINDS};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

const INDEX: &str = "apiVersion: v1
entries:
  redis:
  - {name: redis, version: 1.2.5, urls: [a]}
  - {name: redis, version: 2.0.0, urls: [a]}
  - {name: redis, version: 1.3.0-rc.1, urls: [a]}
  - {name: redis, version: 1.2.7, urls: [a]}
  - {name: redis, version: 1.9.0, urls: [a]}
  postgresql:
  - {name: postgresql, version: 13.1.0, urls: [a]}
  - {name: postgresql, version: 12.0.0, urls: [a]}
  - {name: postgresql, version: 12.5.9, urls: [a]}
  common:
  - {name: common, version: 1.17.1, urls: [a]}
  - {name: common, version: 1.18.0, urls: [a]}
  - {name: common, version: 2.2.3+b1, urls: [a]}
  odd:
  - {name: odd, version: \"1.2\", urls: [a]}
  - {name: odd, version: 1.1.0, urls: [a]}
";

/// With their mode: `true` is `--update`.
const FIXTURES: [(&str, bool); 6] = [
    ("block", false),
    ("flow", false),
    ("quoted", false),
    ("crlf", false),
    ("comments", false),
    ("update", true),
];

fn fixture(stem: &str) -> String {
    let file = format!("tests/fixtures/deps-{stem}.yaml");
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap()
}

/// The repository `https://r/x` and the registry `h.example`.
struct Charts(MockServer);

impl Charts {
    async fn start() -> Self {
        let server = MockServer::start().await;
        let tags = serde_json::json!({ "tags": ["1.2.5", "1.2.7", "1.9.0", "2.0.0", "latest"] });
        for (at, answer) in [
            (
                "/x/index.yaml",
                ResponseTemplate::new(200).set_body_string(INDEX),
            ),
            (
                "/v2/p/redis/tags/list",
                ResponseTemplate::new(200).set_body_json(tags),
            ),
        ] {
            let mock = Mock::given(path(at)).respond_with(answer);
            mock.mount(&server).await;
        }
        Self(server)
    }

    /// `text` after a run on it as a `Chart.yaml`, and the rows.
    async fn run(&self, name: &str, text: &str, update: bool) -> (String, Vec<Row>) {
        let mut env = ResolverEnv::default();
        env.base_urls.helm.insert("r".into(), self.0.uri());
        let hosts = HashMap::from([("h.example".to_string(), self.0.uri())]);
        let policy = UpdatePolicy {
            enabled: update,
            ..UpdatePolicy::for_tests()
        };
        let ctx =
            Ctx::new(policy, 0, env).with_oci(Ok(RegistryClient::new(Default::default(), hosts)));
        let selection = Selection {
            aliases: BTreeMap::from([("stable".into(), "https://r/x".into())]),
            ..KindSet::defaults(&KINDS).into()
        };
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("deps-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Chart.yaml");
        std::fs::write(&file, text).unwrap();
        let options = RunOptions {
            dry_run: false,
            check: false,
            concurrency: 4,
        };
        let rows = pin_file(&Helm, &ctx, &file, "Chart.yaml", &selection, &options)
            .await
            .expect("the fixture parses");
        let after = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        (after, rows)
    }
}

/// One fixture, one mode, one kind of line end.
struct Run {
    name: String,
    update: bool,
    before: String,
    after: String,
    rows: Vec<Row>,
}

/// Every fixture × {pin, update} × {LF, CRLF}.
async fn runs(charts: &Charts, test: &str) -> Vec<Run> {
    let mut out = Vec::new();
    for (stem, _) in FIXTURES {
        let lf = fixture(stem).replace("\r\n", "\n");
        for (ends, before) in [("lf", lf.clone()), ("crlf", lf.replace('\n', "\r\n"))] {
            for update in [false, true] {
                let mode = if update { "update" } else { "pin" };
                let name = format!("{test}-{stem}-{mode}-{ends}");
                let (after, rows) = charts.run(&name, &before, update).await;
                out.push(Run {
                    name,
                    update,
                    before: before.clone(),
                    after,
                    rows,
                });
            }
        }
    }
    assert_eq!(out.len(), 24);
    out
}

fn changed(rows: &[Row]) -> impl Iterator<Item = &Row> {
    let edited = |r: &&Row| matches!(r.status, Status::Pinned | Status::Updated);
    rows.iter().filter(edited)
}

fn scalars(text: &str) -> Vec<ScalarRef> {
    let nodes = yaml::scan(text, ScanOpts::default()).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    let scalar = |n| match n {
        Node::Scalar(s) => Some(s),
        _ => None,
    };
    nodes.into_iter().filter_map(scalar).collect()
}

/// `dependencies[i].version`.
fn is_version(s: &ScalarRef) -> bool {
    matches!(&s.path[..], [PathSeg::Key(root), PathSeg::Index(_), PathSeg::Key(key)]
        if root == "dependencies" && key == "version")
}

/// P1: outside the version tokens the bytes are the same, but for a comment
/// with the old range at the end of the line of a new version.
#[tokio::test]
async fn only_versions_and_comments_change() {
    let charts = Charts::start().await;
    for run in runs(&charts, "bytes").await {
        let (name, old, new) = (&run.name, &run.before, &run.after);
        assert!(changed(&run.rows).count() > 0, "{name}: nothing to see");
        let tokens = |text| scalars(text).into_iter().filter(is_version);
        let (mut o, mut n) = (0, 0);
        let mut range = None;
        for (a, b) in tokens(old).zip(tokens(new)) {
            let gap = with_comment(&old[o..a.span.start], range);
            assert_eq!(new[n..b.span.start], gap, "{name}");
            let kept = a.value == b.value;
            assert!(
                !kept || old[a.span.clone()] == new[b.span.clone()],
                "{name}"
            );
            let exact =
                Version::parse(a.value.trim_start_matches('=')).is_some_and(|v| v.is_full());
            range = (!kept && !exact).then_some(a.value);
            (o, n) = (a.span.end, b.span.end);
        }
        assert_eq!(new[n..], with_comment(&old[o..], range), "{name}");
        assert_eq!(tokens(old).count(), tokens(new).count(), "{name}");
    }
}

/// `gap` with `  # {range}` at the end of its first line.
fn with_comment(gap: &str, range: Option<String>) -> String {
    let Some(range) = range else {
        return gap.to_string();
    };
    let line = gap.split('\n').next().unwrap();
    let line = line.strip_suffix('\r').unwrap_or(line);
    format!("{line}  # {range}{}", &gap[line.len()..])
}

/// P2.
#[tokio::test]
async fn a_second_run_changes_nothing() {
    let charts = Charts::start().await;
    for run in runs(&charts, "twice").await {
        let (again, rows) = charts.run(&run.name, &run.after, run.update).await;
        assert_eq!(again, run.after, "{}", run.name);
        assert_eq!(changed(&rows).count(), 0, "{}: {rows:?}", run.name);
    }
}

/// P3: Helm takes what was written, whatever the repository has later.
#[tokio::test]
async fn pinned_versions_are_exact() {
    let charts = Charts::start().await;
    for run in runs(&charts, "exact").await {
        for row in changed(&run.rows) {
            let new = row.new.as_deref().unwrap().trim_matches(['"', '\'']);
            let exact = Constraint::parse(new).is_some_and(|c| c.is_exact());
            assert!(exact, "{}: {row:?}", run.name);
        }
    }
}

/// P4: to a YAML reader only the versions of dependencies differ.
#[tokio::test]
async fn only_versions_change_for_a_reader() {
    let charts = Charts::start().await;
    for run in runs(&charts, "reader").await {
        let (old, new) = (scalars(&run.before), scalars(&run.after));
        assert_eq!(old.len(), new.len(), "{}", run.name);
        for (a, b) in old.iter().zip(&new) {
            assert_eq!((&a.path, a.line), (&b.path, b.line), "{}", run.name);
            if !is_version(a) {
                assert_eq!(a.value, b.value, "{}", run.name);
            }
        }
    }
}

/// P5: the comment beside a new pin is a range that has the version.
#[tokio::test]
async fn the_comment_is_the_range_of_the_pin() {
    let charts = Charts::start().await;
    for run in runs(&charts, "range").await {
        let lines: Vec<&str> = run.after.lines().collect();
        let pinned = |r: &&Row| r.status == Status::Pinned;
        for row in run.rows.iter().filter(pinned) {
            let (_, range) = lines[row.line - 1].rsplit_once("  # ").unwrap();
            let new = row.new.as_deref().unwrap().trim_matches(['"', '\'']);
            let version = Version::parse(new).unwrap();
            let matches = Constraint::parse(range).is_some_and(|c| c.matches(&version));
            assert!(matches, "{}: {row:?}", run.name);
        }
    }
}

/// `\r` and a missing last line end, which insta drops, made visible.
fn visible(text: &str) -> String {
    let end = match text.ends_with('\n') {
        true => "",
        false => "\n[no newline at end of file]",
    };
    text.replace('\r', "␍") + end
}

#[tokio::test]
async fn snapshots() {
    let charts = Charts::start().await;
    for (stem, update) in FIXTURES {
        let (after, rows) = charts
            .run(&format!("snap-{stem}"), &fixture(stem), update)
            .await;
        insta::assert_snapshot!(format!("{stem}__file"), visible(&after));
        insta::assert_snapshot!(
            format!("{stem}__human"),
            visible(&Report::new(rows).render_human())
        );
    }
}
