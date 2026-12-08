//! VG4 with the real plugins (V §15.1 row 7; plan §E P-VG4, §G.2; D423): over
//! the gitlab-ci and helm fixtures interleaved in one project, `run_project`
//! (per file) returns the same `Report` and writes the same bytes as
//! `run_project_in` (the project pass), in every mode. Only the files with no
//! `$` are compared: the pass resolves variables, the per-file run does not
//! (D393). The routes are built directly, so the names only decide the order.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::io;
use std::path::Path;

use common::{Fakes, start_fakes};
use pin_core::files::{MemFiles, ProjectFile};
use pin_core::plugin::{DynPlugin, KindSet, PluginMeta, ProjectEnv, ProjectFiles, Selection};
use pin_core::report::{Report, Status};
use pin_core::run::{
    Ctx, Repo, ResolverEnv, Route, RunOptions, UpdatePolicy, now_unix, run_project, run_project_in,
};
use pin_gitlab_ci::GitlabCi;
use pin_helm::Helm;
use support::{Scratch, fakes, group};

const GITLAB_FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../pin-gitlab-ci/tests/fixtures"
);
const MAPS: &[u8] = include_bytes!("../../pin-helm/tests/fixtures/maps.yaml");
const STRINGS: &[u8] = include_bytes!("../../pin-helm/tests/fixtures/strings.yaml");

/// The helm copies are named to sort between gitlab-ci files, and the two
/// error files are gitlab-ci's: a parse error and a read error (invalid
/// UTF-8).
const EXTRA: &[(&str, &[u8], &str)] = &[
    ("ci-f-maps.values.yaml", MAPS, "helm"),
    ("ci-s-strings.values.yaml", STRINGS, "helm"),
    ("broken.gitlab-ci.yml", b"a: [\n", "gitlab-ci"),
    ("bad.gitlab-ci.yml", b"image: \xff\n", "gitlab-ci"),
];

/// Every corpus file with no `$` as (display name, bytes, plugin id), sorted
/// by name.
fn corpus() -> Vec<(String, Vec<u8>, &'static str)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(GITLAB_FIXTURES).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "yml") {
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            all.push((name, std::fs::read(&path).unwrap(), "gitlab-ci"));
        }
    }
    assert_eq!(all.len(), 21, "the gitlab-ci fixtures");
    for (name, bytes, id) in EXTRA {
        all.push((name.to_string(), bytes.to_vec(), *id));
    }
    all.retain(|(_, bytes, _)| !bytes.contains(&b'$'));
    all.sort();
    let switches = all.windows(2).filter(|w| w[0].2 != w[1].2).count();
    assert!(switches >= 3, "the plugins interleave: {switches} switches");
    all
}

/// The resolvers of a run, pointed at the fakes (also `quay.io`, which the
/// pin-helm fixtures name; as helm_values.rs).
fn env(f: &Fakes) -> ResolverEnv {
    let (registry, gitlab) = (f.registry.uri(), f.gitlab.uri());
    let mut env = ResolverEnv::default();
    env.base_urls
        .registry
        .insert("quay.io".to_string(), registry.clone());
    fakes(registry, gitlab)(&mut env);
    env
}

/// A fresh copy of the corpus.
fn copy(tag: &str, corpus: &[(String, Vec<u8>, &'static str)]) -> Scratch {
    let dir = Scratch(group(&format!("parity-{tag}")));
    for (name, bytes, _) in corpus {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    dir
}

/// One route per corpus file, in corpus order.
fn routes<'a>(
    dir: &Path,
    corpus: &[(String, Vec<u8>, &'static str)],
    plugins: &[(&'static str, &'a dyn DynPlugin, &'a Selection)],
) -> Vec<Route<'a>> {
    corpus
        .iter()
        .map(|(name, _, id)| {
            let (_, plugin, sel) = plugins.iter().find(|(p, _, _)| p == id).unwrap();
            Route {
                plugin: *plugin,
                sel,
                path: dir.join(name),
                display: name.clone(),
            }
        })
        .collect()
}

/// The GitLab host of the fakes (also the project's primary host).
const HOST: &str = "gitlab.com";

/// The project environment of the pass over `root`.
fn project_env(root: &Path) -> ProjectEnv {
    ProjectEnv {
        git_root: root.to_path_buf(),
        gitlab_primary: HOST.into(),
        gitlab_explicit: true,
        gitlab_hosts: vec![HOST.into()],
        ..ProjectEnv::default()
    }
}

/// The reader: the file table as the files of a `MemFiles` (ids = table
/// order, as `MemFiles` assigns them), as `pin-gitlab-ci/tests/pass_flow.rs`;
/// an unreadable file stays in the table, so the pass runs over the whole
/// corpus (an `Err` from the reader would send the project per file).
fn mem(table: Vec<ProjectFile>) -> io::Result<Box<dyn ProjectFiles + Sync>> {
    let mut m = MemFiles::new();
    for f in &table {
        m = match f.text.as_deref() {
            Ok(text) => m.run(&f.rel, text),
            Err(e) => m.unreadable(&f.rel, e),
        };
    }
    Ok(Box::new(m))
}

/// P-VG4: for update off and on × write, dry run, check, `run_project` on
/// copy A (per file) and `run_project_in` on copy B (the pass) give equal
/// reports and equal bytes.
#[tokio::test]
async fn run_project_matches_run_project_in_over_corpora() {
    let f = start_fakes().await;
    let corpus = corpus();
    let (gitlab, helm) = (GitlabCi, Helm);
    let (gitlab_sel, helm_sel): (Selection, Selection) = (
        KindSet::defaults(gitlab.kinds()).into(),
        KindSet::defaults(helm.kinds()).into(),
    );
    let plugins: [(&'static str, &dyn DynPlugin, &Selection); 2] = [
        ("gitlab-ci", &gitlab, &gitlab_sel),
        ("helm", &helm, &helm_sel),
    ];
    let now = now_unix();
    let modes = [(false, false), (true, false), (false, true)];
    let mut statuses = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for enabled in [false, true] {
        for (dry_run, check) in modes {
            let o = RunOptions {
                dry_run,
                check,
                concurrency: 4,
            };
            let ctx = || {
                let update = UpdatePolicy {
                    enabled,
                    ..UpdatePolicy::for_tests()
                };
                Ctx::new(update, now, env(&f))
            };
            let label = format!("update {enabled}, dry_run {dry_run}, check {check}");
            let (a, b) = (copy("file", &corpus), copy("pass", &corpus));
            let per_file = run_project(&routes(&a, &corpus, &plugins), &ctx(), o).await;
            let read = |_: &Path, t: Vec<ProjectFile>, _: u32| mem(t);
            let repo = Repo {
                root: &b,
                reader: &read,
                env: project_env(&b),
            };
            let pass = run_project_in(&routes(&b, &corpus, &plugins), &ctx(), o, &repo).await;

            assert_eq!(pass, per_file, "report: {label}");
            for (name, _, _) in &corpus {
                let bytes = |dir: &Path| std::fs::read(dir.join(name)).unwrap();
                assert!(bytes(&b) == bytes(&a), "bytes of {name}: {label}");
            }
            note(&pass, &mut statuses, &mut ids);
        }
    }
    // The fakes really resolved: both plugins have rows, and some pinned and
    // some updated.
    assert_eq!(ids.into_iter().collect::<Vec<_>>(), ["gitlab-ci", "helm"]);
    assert!(statuses.contains(&Status::Pinned), "no pinned row");
    assert!(statuses.contains(&Status::Updated), "no updated row");
}

/// What the corpus run covered.
fn note(
    report: &Report,
    statuses: &mut Vec<Status>,
    ids: &mut std::collections::BTreeSet<&'static str>,
) {
    for r in &report.results {
        statuses.push(r.status);
        ids.insert(r.plugin);
    }
}
