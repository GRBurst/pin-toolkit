//! The project pass at library level (V1d2b.T19; D392–D404, §F.10):
//! `run_project_in` with [`GitlabCi`], a `MemFiles` reader over the file
//! table and the fakes of `tests/common`; rows, `var` and the written bytes.

mod common;

use std::io;
use std::path::{Path, PathBuf};

use common::*;
use pin_core::files::{MemFiles, ProjectFile};
use pin_core::plugin::{DynPlugin, KindSet, ProjectEnv, ProjectFiles, Selection};
use pin_core::report::Report;
use pin_core::run::{
    Ctx, Repo, ResolverEnv, Route, RunOptions, UpdatePolicy, now_unix, run_project, run_project_in,
};
use pin_gitlab_ci::{GitlabCi, KINDS};

/// The GitLab host of every test (the fake GitLab answers it).
const HOST: &str = "gitlab.com";
const CI: &str = ".gitlab-ci.yml";

/// A scratch repository under the crate's `.tmp/`, removed on drop.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(test: &str, files: &[(&str, &str)]) -> Scratch {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!(".tmp/pass-flow-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, text) in files {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    Scratch(dir)
}

fn ctx(f: &Fakes, update: bool) -> Ctx {
    let update = UpdatePolicy {
        enabled: update,
        ..UpdatePolicy::for_tests()
    };
    let mut env = ResolverEnv::default();
    env.gitlab.primary = HOST.into();
    Ctx::new(update, now_unix(), env)
        .with_oci(Ok(registry_client(f)))
        .with_gitlab(HOST, Ok(gitlab_client(f)))
}

fn project_env(root: &Path) -> ProjectEnv {
    ProjectEnv {
        git_root: root.to_path_buf(),
        gitlab_primary: HOST.into(),
        gitlab_explicit: true,
        gitlab_hosts: vec![HOST.into()],
        ..ProjectEnv::default()
    }
}

/// The reader: the file table as run files of a `MemFiles` (ids = table
/// order, as `MemFiles` assigns them).
fn mem(table: Vec<ProjectFile>) -> io::Result<Box<dyn ProjectFiles + Sync>> {
    let mut m = MemFiles::new();
    for f in &table {
        let text = f.text.as_deref().map_err(|e| io::Error::other(e.clone()))?;
        m = m.run(&f.rel, text);
    }
    Ok(Box::new(m))
}

/// One run over `files` (pin mode unless `update`): through the pass
/// (`run_project_in`) when `pass`, else per file (`run_project`). The
/// report and every file's text afterwards, in `files` order.
async fn run(
    f: &Fakes,
    test: &str,
    files: &[(&str, &str)],
    update: bool,
    pass: bool,
) -> (Report, Vec<String>) {
    let dir = scratch(test, files);
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let plugin: &dyn DynPlugin = &GitlabCi;
    let routes: Vec<Route> = (files.iter())
        .map(|(rel, _)| Route {
            plugin,
            sel: &sel,
            path: dir.0.join(rel),
            display: rel.to_string(),
        })
        .collect();
    let o = RunOptions {
        dry_run: false,
        check: false,
        concurrency: 4,
    };
    let ctx = ctx(f, update);
    let read = |_: &Path, t: Vec<ProjectFile>, _: u32| mem(t);
    let report = if pass {
        let repo = Repo {
            root: &dir.0,
            reader: &read,
            env: project_env(&dir.0),
        };
        run_project_in(&routes, &ctx, o, &repo).await
    } else {
        run_project(&routes, &ctx, o).await
    };
    let texts = (files.iter())
        .map(|(rel, _)| std::fs::read_to_string(dir.0.join(rel)).unwrap())
        .collect();
    (report, texts)
}

/// Join B1 (T8 vs per file): a one-word foreign comment after an unpinned
/// token is user text, not a recorded tag. The group path writes the same
/// bytes as the per-file path (`policy.rs` `written`: `  # <tag>` appended
/// after it) and never drops it: the literal component per file
/// (`run_project`), its computed-host twin as a group of the pass.
#[tokio::test]
async fn group_comment_rule_equals_per_file() {
    let fakes = start_fakes().await;
    let literal = "include:\n  - component: gitlab.com/g/p/name@1.0.0  # foo\n";
    let computed = literal.replace("gitlab.com/", "$CI_SERVER_FQDN/");
    let per_file = run(&fakes, "cmt-file", &[(CI, literal)], false, false).await;
    let twin = run(&fakes, "cmt-twin", &[(CI, &computed)], false, true).await;
    let written = &per_file.1[0];
    assert_ne!(written, literal, "the per-file path pins: {:?}", per_file.0);
    assert!(written.contains("  # foo  # 1.0.0\n"), "{written}");
    let twin_want = written.replace("gitlab.com/", "$CI_SERVER_FQDN/");
    assert_eq!(twin.1[0], twin_want, "{:?}", twin.0);
}
