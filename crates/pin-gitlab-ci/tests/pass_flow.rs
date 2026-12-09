//! The project pass at library level (V1d2b.T19; D392–D404, §F.10):
//! `run_project_in` with [`GitlabCi`], a `MemFiles` reader over the file
//! table and the fakes of `tests/common`; rows, `var` and the written bytes.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use common::*;
use pin_core::files::{MemFiles, ProjectFile};
use pin_core::oci::{ImageRef, RegistryClient};
use pin_core::origin::Project;
use pin_core::plugin::{
    DynPlugin, Finding, ImagePaths, KindSet, KindSpec, Plugin, PluginMeta, ProjectEnv,
    ProjectFiles, RefPatterns, ScanError, Selection, Source,
};
use pin_core::report::{Report, Row, Status};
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

/// The fakes on a fresh ctx; the fake registry also answers `hosts` (the
/// hosts the uses compose to), so no test reaches the network.
fn ctx(f: &Fakes, update: bool, hosts: &BTreeSet<String>) -> Ctx {
    let update = UpdatePolicy {
        enabled: update,
        ..UpdatePolicy::for_tests()
    };
    let mut env = ResolverEnv::default();
    env.gitlab.primary = HOST.into();
    let all = MAPPED_HOSTS
        .iter()
        .map(|h| h.to_string())
        .chain(hosts.iter().cloned());
    let registry = RegistryClient::new(
        Default::default(),
        all.map(|h| (h, f.registry.uri())).collect(),
    );
    Ctx::new(update, now_unix(), env)
        .with_oci(Ok(registry))
        .with_gitlab(HOST, Ok(gitlab_client(f)))
}

/// `files` as the run files of a `MemFiles`, in order.
fn mem_of(files: &[(&str, &str)]) -> MemFiles {
    (files.iter()).fold(MemFiles::new(), |m, (rel, text)| m.run(rel, text))
}

/// The model of `files` (the first model of a pass over them).
fn model_of(files: &MemFiles) -> Option<Project<impl Sized>> {
    let sel = Selection::from(KindSet::defaults(&KINDS));
    GitlabCi.project(files, &project_env(Path::new(".")), &sel)
}

/// The registry hosts the uses of `files` compose to.
fn hosts_of(files: &[(&str, &str)]) -> BTreeSet<String> {
    let mem = mem_of(files);
    let Some(p) = model_of(&mem) else {
        return BTreeSet::new();
    };
    (p.uses.iter())
        .filter_map(|u| u.value.as_ref().ok())
        .filter_map(|c| ImageRef::parse(&c.text()).ok())
        .map(|r| r.host_str().to_string())
        .collect()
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
    let sel = Selection::from(KindSet::defaults(&KINDS));
    run_sel(f, test, files, update, pass, &sel).await
}

/// [`run`] with the selection `sel`.
async fn run_sel(
    f: &Fakes,
    test: &str,
    files: &[(&str, &str)],
    update: bool,
    pass: bool,
    sel: &Selection,
) -> (Report, Vec<String>) {
    let dir = scratch(test, files);
    let plugin: &dyn DynPlugin = &GitlabCi;
    let routes: Vec<Route> = (files.iter())
        .map(|(rel, _)| Route {
            plugin,
            sel,
            path: dir.0.join(rel),
            display: rel.to_string(),
        })
        .collect();
    let o = RunOptions {
        dry_run: false,
        check: false,
        concurrency: 4,
    };
    let ctx = ctx(f, update, &hosts_of(files));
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

/// The pass over `files` in pin mode: the report and the texts after it.
async fn pass(f: &Fakes, test: &str, files: &[(&str, &str)]) -> (Report, Vec<String>) {
    run(f, test, files, false, true).await
}

/// The fake registry's digest of `repo:reference`.
fn digest(repo_reference: &str) -> String {
    format!("sha256:{}", fake_hex(repo_reference, 64))
}

/// `(file, line, status)` of every row, in report order.
fn states(r: &Report) -> Vec<(&str, usize, Status)> {
    (r.results.iter())
        .map(|row| (row.file.as_str(), row.line, row.status))
        .collect()
}

/// The group variable of `row` and its use sites, sorted.
fn var_of(row: &Row) -> (Option<&str>, Vec<(&str, usize)>) {
    let Some(v) = &row.var else {
        return (None, Vec::new());
    };
    let mut uses: Vec<_> = v.uses.iter().map(|u| (u.file.as_str(), u.line)).collect();
    uses.sort();
    (v.variable.as_deref(), uses)
}

/// S1: one shared image variable, used in the root and in a local include.
const S1: &str = "variables:\n  GO_IMAGE: ghcr.io/teamc/golang:1.26\ninclude:\n  - local: ci/build.yml\ntest:\n  image: $GO_IMAGE\n";
const S1_BUILD: &str = "build:\n  image: $GO_IMAGE\n";
/// S3: a tag variable (`variable-part`, on by default).
const S3: &str = "variables:\n  TAG: \"1.2.0\"\nbuild:\n  image: ghcr.io/teama/app:$TAG\n";
/// S4: one tag for two artifacts, and a literal pin beside it.
const S4: &str = "variables:\n  TAG: \"1.2.0\"\na:\n  image: ghcr.io/teama/app:$TAG\nb:\n  image: ghcr.io/teama/worker:$TAG\nc:\n  image: ghcr.io/teama/other:3.0\n";
/// S6: a name defined nowhere in the CI files.
const S6: &str = "build:\n  image: $DEV_MODEL_VERSION_IMAGE\n";
/// S7: a job variable overrides the top-level one of the same name.
const S7: &str = "variables:\n  IMG: ghcr.io/org/app:1.0\na:\n  image: $IMG\nb:\n  variables:\n    IMG: ghcr.io/org/tool:2.0\n  image: $IMG\n";
/// §G.5: one tag for `app:1.0` and `app:1.0-slim` (rule 1 refuses; the
/// post-check is the backstop).
const G5: &str = "variables:\n  TAG: \"1.0\"\nj1:\n  image: ghcr.io/reg/app:$TAG\nj2:\n  image: ghcr.io/reg/app:$TAG-slim\n";

/// S1: one row `pinned` at the definition, `variable = GO_IMAGE`, `uses` =
/// both sites; only the definition's bytes change.
#[tokio::test]
async fn s01_shared_image_variable() {
    let fakes = start_fakes().await;
    let files = [(CI, S1), ("ci/build.yml", S1_BUILD)];
    let (report, texts) = pass(&fakes, "s01", &files).await;
    assert_eq!(states(&report), [(CI, 2, Status::Pinned)], "{report:?}");
    let want = (Some("GO_IMAGE"), vec![(CI, 6), ("ci/build.yml", 2)]);
    assert_eq!(var_of(&report.results[0]), want);
    let old = "ghcr.io/teamc/golang:1.26";
    let pinned = format!("{old}@{}", digest("teamc/golang:1.26"));
    assert_eq!(report.results[0].new.as_deref(), Some(pinned.as_str()));
    assert_eq!(texts, [S1.replace(old, &pinned), S1_BUILD.to_string()]);
}

/// S3: pinned at `TAG`: `"1.2.0@sha256:<d>"`.
#[tokio::test]
async fn s03_tag_variable_part() {
    let fakes = start_fakes().await;
    let (report, texts) = pass(&fakes, "s03", &[(CI, S3)]).await;
    assert_eq!(states(&report), [(CI, 2, Status::Pinned)], "{report:?}");
    assert_eq!(var_of(&report.results[0]), (Some("TAG"), vec![(CI, 4)]));
    let pinned = format!("\"1.2.0@{}\"", digest("teama/app:1.2.0"));
    assert_eq!(texts, [S3.replace("\"1.2.0\"", &pinned)]);
}

/// S4: `unresolved ($TAG is used for different artifacts: …)` at `TAG`,
/// nothing written for it; the literal pin beside it is unaffected.
#[tokio::test]
async fn s04_two_artifacts_unresolved() {
    let fakes = start_fakes().await;
    let (report, texts) = pass(&fakes, "s04", &[(CI, S4)]).await;
    let want = [(CI, 2, Status::Unresolved), (CI, 8, Status::Pinned)];
    assert_eq!(states(&report), want, "{report:?}");
    let reason = report.results[0].reason.as_deref().unwrap_or_default();
    assert!(
        reason.starts_with("$TAG is used for different artifacts"),
        "{reason}"
    );
    assert_eq!(var_of(&report.results[0]).0, Some("TAG"));
    let other = "ghcr.io/teama/other:3.0";
    let pinned = format!("{other}@{}", digest("teama/other:3.0"));
    assert_eq!(texts, [S4.replace(other, &pinned)]);
}

/// S6 (delta review H1): an undefined name → one `skipped` row at the use
/// site with row 15's text (through `rows::failed`); nothing written.
#[tokio::test]
async fn s06_undefined_skipped() {
    let fakes = start_fakes().await;
    let (report, texts) = pass(&fakes, "s06", &[(CI, S6)]).await;
    assert_eq!(states(&report), [(CI, 2, Status::Skipped)], "{report:?}");
    let reason = "$DEV_MODEL_VERSION_IMAGE is not defined in the CI files \
                  (a settings, group, instance or run-time variable)";
    assert_eq!(report.results[0].reason.as_deref(), Some(reason));
    assert_eq!(texts, [S6]);
}

/// S7: the job's definition is pinned for that job; the top-level one for
/// the other jobs.
#[tokio::test]
async fn s07_job_override() {
    let fakes = start_fakes().await;
    let (report, texts) = pass(&fakes, "s07", &[(CI, S7)]).await;
    let want = [(CI, 2, Status::Pinned), (CI, 7, Status::Pinned)];
    assert_eq!(states(&report), want, "{report:?}");
    assert_eq!(var_of(&report.results[0]), (Some("IMG"), vec![(CI, 4)]));
    assert_eq!(var_of(&report.results[1]), (Some("IMG"), vec![(CI, 8)]));
    let mut want = S7.to_string();
    for (old, repo) in [
        ("ghcr.io/org/app:1.0", "org/app:1.0"),
        ("ghcr.io/org/tool:2.0", "org/tool:2.0"),
    ] {
        want = want.replace(old, &format!("{old}@{}", digest(repo)));
    }
    assert_eq!(texts, [want]);
}

/// The S-shapes of this file, one project each.
fn shapes() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    vec![
        ("s01", vec![(CI, S1), ("ci/build.yml", S1_BUILD)]),
        ("s03", vec![(CI, S3)]),
        ("s04", vec![(CI, S4)]),
        ("s06", vec![(CI, S6)]),
        ("s07", vec![(CI, S7)]),
        ("g5", vec![(CI, G5)]),
    ]
}

/// S15 (D293): run 2 over run 1's bytes changes no byte; every row is `ok`,
/// `skipped` or an unresolved row run 1 had (same site and cause).
#[tokio::test]
async fn s15_second_run_edits_nothing() {
    let fakes = start_fakes().await;
    for (name, files) in shapes() {
        let (one, texts) = pass(&fakes, &format!("s15-{name}-1"), &files).await;
        let again: Vec<(&str, &str)> = (files.iter().zip(&texts))
            .map(|((rel, _), t)| (*rel, t.as_str()))
            .collect();
        let (two, texts2) = pass(&fakes, &format!("s15-{name}-2"), &again).await;
        assert_eq!(texts2, texts, "{name}: run 2 wrote: {two:?}");
        // The same unresolved rows: site and cause. The text after the
        // cause quotes the uses' values, which run 1 may have pinned (§G.5:
        // `app:$TAG-slim` pinned at its own token, `TAG` still refused).
        let unresolved = |r: &Report| -> BTreeSet<(String, usize, String)> {
            let cause = |row: &Row| {
                let reason = row.reason.as_deref().unwrap_or_default();
                reason.split(": ").next().unwrap_or_default().to_string()
            };
            (r.results.iter())
                .filter(|row| row.status == Status::Unresolved)
                .map(|row| (row.file.clone(), row.line, cause(row)))
                .collect()
        };
        for row in &two.results {
            let fine = matches!(
                row.status,
                Status::Ok | Status::Skipped | Status::Unresolved
            );
            assert!(fine, "{name}: run 2 row {row:?}");
        }
        assert_eq!(unresolved(&two), unresolved(&one), "{name}");
    }
}

/// A use's identity across the two models: file, 1-based line, kind and
/// its rank among those (edits never add a line break).
type UseKey = (String, usize, &'static str, usize);

/// Every use of `files`' model with its composed text (`Err`: the reason).
fn uses_of(files: &MemFiles) -> BTreeMap<UseKey, Result<String, String>> {
    let Some(p) = model_of(files) else {
        return BTreeMap::new();
    };
    let mut rank: BTreeMap<(String, usize, &'static str), usize> = BTreeMap::new();
    (p.uses.iter())
        .map(|u| {
            let rel = files.rel(u.at.file).unwrap_or_default().to_string();
            let at = (rel, u.at.line + 1, u.kind);
            let n = rank.entry(at.clone()).or_default();
            let key = (at.0, at.1, at.2, *n);
            *n += 1;
            let value = u.value.as_ref().map(|c| c.text());
            (key, value.map_err(|f| f.reason.text.to_string()))
        })
        .collect()
}

/// The `(file, line)` sites a run edited: each pinned or updated row's own
/// site and its group's use sites.
fn edited_sites(r: &Report) -> BTreeSet<(String, usize)> {
    let edited = |row: &&Row| matches!(row.status, Status::Pinned | Status::Updated);
    (r.results.iter().filter(edited))
        .flat_map(|row| {
            let uses = row.var.iter().flat_map(|v| &v.uses);
            let uses = uses.map(|u| (u.file.clone(), u.line));
            std::iter::once((row.file.clone(), row.line)).chain(uses)
        })
        .collect()
}

/// VD16: for every fixture with `$` (and the shapes above, §G.5 among
/// them), run 1's edits change no use outside the edited groups: each
/// other use composes to the same text in a second model over the written
/// bytes, and no use appears or vanishes; inside them, every edited row is
/// `ok` on run 2 (the uses compose to pinned references). Derived from the
/// two models and the reports, no literal.
#[tokio::test]
async fn vd16_property_over_fixtures() {
    let fakes = start_fakes().await;
    let fixtures = fixtures();
    let mut inputs: Vec<(String, Vec<(&str, &str)>)> = (fixtures.iter())
        .filter(|fx| fx.text.contains('$'))
        .map(|fx| (fx.stem.clone(), vec![(fx.name.as_str(), fx.text.as_str())]))
        .collect();
    assert!(inputs.len() >= 7, "fixtures with `$`: {}", inputs.len());
    inputs.extend(shapes().into_iter().map(|(n, f)| (n.to_string(), f)));
    let mut groups_edited = 0;
    for (name, files) in &inputs {
        let first = uses_of(&mem_of(files));
        let (report, texts) = pass(&fakes, &format!("vd16-{name}"), files).await;
        let written: Vec<(&str, &str)> = (files.iter().zip(&texts))
            .map(|((rel, _), t)| (*rel, t.as_str()))
            .collect();
        let second = uses_of(&mem_of(&written));
        let edited = edited_sites(&report);
        let outside = |k: &UseKey| !edited.contains(&(k.0.clone(), k.1));
        for (k, v) in first.iter().filter(|(k, _)| outside(k)) {
            assert_eq!(
                second.get(k),
                Some(v),
                "{name}: use {k:?} changed: {report:?}"
            );
        }
        for k in second.keys().filter(|k| outside(k)) {
            assert!(first.contains_key(k), "{name}: new use {k:?}");
        }
        // Inside the edited groups each use composes to its planned text:
        // a pinned reference, so run 2 finds every edited row `ok` there.
        let (again, _) = pass(&fakes, &format!("vd16-{name}-2"), &written).await;
        let ok: BTreeSet<_> = (again.results.iter())
            .filter(|r| r.status == Status::Ok)
            .map(|r| (r.file.as_str(), r.line))
            .collect();
        let pinned = |r: &&Row| matches!(r.status, Status::Pinned | Status::Updated);
        for row in report.results.iter().filter(pinned) {
            let at = (row.file.as_str(), row.line);
            assert!(
                ok.contains(&at),
                "{name}: {row:?} not `ok` on run 2: {again:?}"
            );
        }
        groups_edited += (report.results.iter())
            .filter(|r| r.var.is_some() && matches!(r.status, Status::Pinned | Status::Updated))
            .count();
    }
    assert!(
        groups_edited >= 4,
        "the property saw {groups_edited} edited groups"
    );
}

/// Checkpoint 2b H1a: an anchored literal that job `a` reads as its image
/// through an alias (no `$`: not a use, no per-file target) is `IMG`'s
/// value, and `b` composes `IMG` into another artifact. The group must not
/// write `b`'s digest where `a` reads `reg.example.com/app:1.0`.
const H1A: &str = ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\na:\n  image: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
/// Checkpoint 2b H1b: the anchor is job `a`'s own image, a per-file target
/// that the selection filters out (`ignore`).
const H1B: &str = "a:\n  image: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
/// H1b with the anchor at a `services` item (the `service` kind off).
const H1B_SERVICE: &str = "a:\n  services:\n    - &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
/// H1b with `IMG` read through `!reference` (and `ignore`).
const H1B_REFERENCE: &str = "a:\n  image: reg.example.com/app:1.0\nvariables:\n  IMG: !reference [a, image]\nb:\n  image: other.example.com/mirror/$IMG\n";

/// The selection of every kind but `off`, ignoring `ignore`.
fn sel_with(off: Option<&'static str>, ignore: &[&str]) -> Selection {
    let mut kinds = KindSet::defaults(&KINDS);
    if let Some(k) = off {
        kinds.set(k, false);
    }
    let mut sel = Selection::from(kinds);
    sel.ignore = RefPatterns::new(ignore.iter().map(|p| p.to_string()));
    sel
}

/// The pass over `text` with `sel` writes nothing, and `IMG`'s group row
/// at line `site` is `skipped` with a reason (never `pinned`).
async fn group_refused(test: &str, text: &str, sel: &Selection, site: usize) {
    let fakes = start_fakes().await;
    let (report, texts) = run_sel(&fakes, test, &[(CI, text)], false, true, sel).await;
    assert_eq!(texts, [text], "{test}: written: {report:?}");
    let row = (report.results.iter()).find(|r| {
        r.line == site && r.var.as_ref().and_then(|v| v.variable.as_deref()) == Some("IMG")
    });
    let row = row.unwrap_or_else(|| panic!("{test}: no IMG row at {site}: {report:?}"));
    assert_eq!(row.status, Status::Skipped, "{test}: {row:?}");
    assert!(row.reason.is_some(), "{test}: {row:?}");
}

/// H1a (default settings): `a`'s alias read is an occurrence of `IMG`
/// (rule 2), so the group is refused.
#[tokio::test]
async fn h1a_alias_literal_reader_of_prefixed_use() {
    let sel = Selection::from(KindSet::defaults(&KINDS));
    group_refused("h1a", H1A, &sel, 2).await;
}

/// H1b: the ignored per-file target at the edit site is reserved.
#[tokio::test]
async fn h1b_anchored_literal_ignored_not_written() {
    let sel = sel_with(None, &["reg.example.com/app:*"]);
    group_refused("h1b-ignore", H1B, &sel, 2).await;
}

/// H1b: the deselected `service` target at the edit site is reserved.
#[tokio::test]
async fn h1b_anchored_literal_kind_off_not_written() {
    let sel = sel_with(Some("service"), &[]);
    group_refused("h1b-kind", H1B_SERVICE, &sel, 3).await;
}

/// H1b: `IMG` reads the ignored image through `!reference`.
#[tokio::test]
async fn h1b_reference_literal_ignored_not_written() {
    let sel = sel_with(None, &["reg.example.com/app:*"]);
    group_refused("h1b-ref", H1B_REFERENCE, &sel, 2).await;
}

/// F3 (X1 lane, image-paths alias): `variables.TOOLS_IMAGE` is a configured
/// image path that reads the anchored literal through an alias (no `$`: no
/// use, no per-file target). `IMG` reads it too, and `b` composes `IMG` into
/// another artifact: the group must not write the mirror's digest where
/// `TOOLS_IMAGE` reads `reg.example.com/app:1.0`.
const F3_ALIAS: &str = ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  TOOLS_IMAGE: *i\n  IMG: *i\nb:\n  image: other.example.com/mirror/$IMG\n";
/// F3 with both variables reading `.x.img` through `!reference`.
const F3_REFERENCE: &str = ".x:\n  img: reg.example.com/app:1.0\nvariables:\n  TOOLS_IMAGE: !reference [.x, img]\n  IMG: !reference [.x, img]\nb:\n  image: other.example.com/mirror/$IMG\n";

/// [`sel_with`] plus the `image-paths` entry `variables.TOOLS_IMAGE`.
fn sel_tools(ignore: &[&str]) -> Selection {
    let mut sel = sel_with(None, ignore);
    sel.image_paths = ImagePaths::parse_all(["variables.TOOLS_IMAGE"]).unwrap();
    sel
}

/// F3: the image path's alias read is an occurrence of `IMG`: refused.
#[tokio::test]
async fn f3_image_path_alias_reader_of_prefixed_use() {
    group_refused("f3-alias", F3_ALIAS, &sel_tools(&[]), 2).await;
}

/// F3: the same through `!reference`.
#[tokio::test]
async fn f3_image_path_reference_reader_of_prefixed_use() {
    group_refused("f3-ref", F3_REFERENCE, &sel_tools(&[]), 2).await;
}

/// F3: `ignore` filters no per-file target there (there is none), so no
/// reserved site stops the group; the read still does.
#[tokio::test]
async fn f3_image_path_alias_reader_ignored() {
    let sel = sel_tools(&["reg.example.com/app:*"]);
    group_refused("f3-ignore", F3_ALIAS, &sel, 2).await;
}

/// F3 guard: a literal at the image path is its own per-file target, not an
/// alias read: one edit, pinned with its own digest (T43 N1).
#[tokio::test]
async fn f3_image_path_literal_keeps_its_pin() {
    let fakes = start_fakes().await;
    let text = "variables:\n  TOOLS_IMAGE: reg.example.com/app:1.0\na:\n  image: $TOOLS_IMAGE\n";
    let sel = sel_tools(&[]);
    let (report, texts) = run_sel(&fakes, "f3-literal", &[(CI, text)], false, true, &sel).await;
    let want = format!("reg.example.com/app:1.0@{}", digest("app:1.0"));
    assert_eq!(
        texts[0],
        text.replace("reg.example.com/app:1.0", &want),
        "{report:?}"
    );
    assert_eq!(states(&report), [(CI, 2, Status::Pinned)], "{report:?}");
}

/// F4 (rule2 image-path waiver): `MIRROR` is a declared image path, an
/// explicit use of `IMG`'s group that composes another artifact; `c` uses
/// the same. The declaration waives no reader that reads another value:
/// `TOOLS_IMAGE` reads `reg.example.com/app:1.0` through the alias.
const F4_MIRROR: &str = ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  TOOLS_IMAGE: *i\n  IMG: *i\n  MIRROR: other.example.com/mirror/$IMG\nc:\n  image: other.example.com/mirror/$IMG\n";
/// F4 with H1a's reader, job `a`'s image through the alias.
const F4_H1A: &str = ".x:\n  img: &i reg.example.com/app:1.0\nvariables:\n  IMG: *i\n  MIRROR: other.example.com/mirror/$IMG\na:\n  image: *i\nc:\n  image: other.example.com/mirror/$IMG\n";

/// The selection with the image paths `paths`.
fn sel_paths(paths: &[&str]) -> Selection {
    let mut sel = sel_with(None, &[]);
    sel.image_paths = ImagePaths::parse_all(paths.iter().copied()).unwrap();
    sel
}

/// F4: an explicit use composing another value waives no alias reader.
#[tokio::test]
async fn f4_image_path_use_of_other_value_beside_image_path_reader() {
    let sel = sel_paths(&["variables.TOOLS_IMAGE", "variables.MIRROR"]);
    group_refused("f4-mirror", F4_MIRROR, &sel, 2).await;
}

/// F4: the same with H1a's image reader.
#[tokio::test]
async fn f4_image_path_use_of_other_value_beside_image_reader() {
    group_refused("f4-h1a", F4_H1A, &sel_paths(&["variables.MIRROR"]), 2).await;
}

/// F4 guard (VD11's case): the declared `TOOLS_IMAGE` and `b` read `IMG`
/// whole, so the script's `$IMG` reads the value the group pins: waived,
/// pinned with `app:1.0`'s digest.
#[tokio::test]
async fn f4_image_path_use_reading_whole_still_pins() {
    let fakes = start_fakes().await;
    let text = "variables:\n  IMG: reg.example.com/app:1.0\n  TOOLS_IMAGE: $IMG\na:\n  script: [docker pull $IMG]\nb:\n  image: $IMG\n";
    let sel = sel_paths(&["variables.TOOLS_IMAGE"]);
    let (report, texts) = run_sel(&fakes, "f4-whole", &[(CI, text)], false, true, &sel).await;
    let want = format!("reg.example.com/app:1.0@{}", digest("app:1.0"));
    assert_eq!(
        texts[0],
        text.replace("reg.example.com/app:1.0", &want),
        "{report:?}"
    );
    assert_eq!(states(&report), [(CI, 2, Status::Pinned)], "{report:?}");
}

/// H2 (T35b, security review 2b P2): the declared `TOOLS_IMAGE` composes
/// `$PFX$IMG`; in the global scope `PFX` is empty, so its text equals `IMG`'s,
/// but `j` sets `PFX` and its script reads `TOOLS_IMAGE`: another artifact.
/// The use is not whole (two parts), so the waiver does not apply: refused.
#[tokio::test]
async fn f4_explicit_use_with_per_job_prefix_refuses() {
    let text = "variables:\n  PFX: \"\"\n  IMG: reg.example.com/app:1.0\n  TOOLS_IMAGE: $PFX$IMG\nj:\n  variables:\n    PFX: other.example.com/mirror/\n  script:\n    - docker pull $TOOLS_IMAGE\n";
    let sel = sel_paths(&["variables.TOOLS_IMAGE"]);
    group_refused("f4-p2", text, &sel, 3).await;
}

/// H2 (T35b, P2B): `IMG` itself holds `${PFX}`, which `j` sets; the
/// declared `TOOLS_IMAGE: $IMG` reads it whole by text, not structurally.
#[tokio::test]
async fn f4_explicit_def_with_inner_var_refuses() {
    let text = "variables:\n  PFX: \"\"\n  IMG: ${PFX}reg.example.com/app:1.0\n  TOOLS_IMAGE: $IMG\nj:\n  variables:\n    PFX: other.example.com/mirror/\n  script:\n    - docker pull $IMG\n";
    let sel = sel_paths(&["variables.TOOLS_IMAGE"]);
    group_refused("f4-p2b", text, &sel, 3).await;
}

/// M1 (T39c) guard: `image-paths` names `IMG`'s own literal (declared, no
/// use), but the group's use does not read `IMG` whole (another artifact;
/// a per-job prefix), so the script still blocks: refused.
#[tokio::test]
async fn f4_declared_definition_with_use_not_whole_refuses() {
    let sel = sel_paths(&["variables.IMG"]);
    let head = "variables:\n  PFX: \"\"\n  IMG: reg.example.com/app:1.0\na:\n  script: [docker pull $IMG]\n";
    let mirror = format!("{head}b:\n  image: other.example.com/mirror/$IMG\n");
    group_refused("m1-mirror", &mirror, &sel, 3).await;
    let prefix =
        format!("{head}b:\n  variables:\n    PFX: other.example.com/mirror/\n  image: $PFX$IMG\n");
    group_refused("m1-prefix", &prefix, &sel, 3).await;
}

/// A plugin without a project model; it finds nothing (M1's other plugin).
struct Other;

impl PluginMeta for Other {
    fn id(&self) -> &'static str {
        "other"
    }

    fn kinds(&self) -> &'static [KindSpec] {
        &[]
    }
}

impl Plugin for Other {
    type Target = ();
    type Parsed = ();

    fn scan(&self, _: &Path, _: &str, _: &KindSet) -> Result<Vec<()>, ScanError> {
        Ok(Vec::new())
    }

    async fn resolve(&self, _: &Ctx, _: &Source<'_>, _: &()) -> Finding {
        unreachable!("Other finds no target")
    }
}

/// M1's foreign file: a pinnable variable in a job (an Orphan pipeline
/// for gitlab-ci, its group named by the orphan note), a top-level image
/// (a per-file target) and `pad` bytes of comment (budget units).
fn foreign(pad: usize) -> String {
    let head = "variables:\n  IMG: reg.example.com/foreign:1.0\nj:\n  image: $IMG\n\
                image: reg.example.com/lit:1.0\n";
    format!("{head}# {}\n", "x".repeat(pad))
}

/// Checkpoint 2b M1: a file routed to another plugin is no run file of
/// gitlab-ci's pass: with `units` set, its bytes do not exhaust the
/// budget (S3's group stays pinned); it gives no orphan note and no
/// registry request for its targets.
async fn foreign_run(test: &str, pad: usize, units: Option<usize>) -> (Report, String, Fakes) {
    let fakes = start_fakes().await;
    let other_text = foreign(pad);
    let files = [(CI, S3), ("values.yaml", other_text.as_str())];
    let dir = scratch(test, &files);
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let none = Selection::from(KindSet::default());
    let (ci, other): (&dyn DynPlugin, &dyn DynPlugin) = (&GitlabCi, &Other);
    let routes = vec![
        Route {
            plugin: ci,
            sel: &sel,
            path: dir.0.join(CI),
            display: CI.to_string(),
        },
        Route {
            plugin: other,
            sel: &none,
            path: dir.0.join("values.yaml"),
            display: "values.yaml".to_string(),
        },
    ];
    let o = RunOptions {
        dry_run: false,
        check: false,
        concurrency: 4,
    };
    let hosts = BTreeSet::from(["reg.example.com".to_string()]);
    let ctx = ctx(&fakes, false, &hosts);
    let read = |_: &Path, t: Vec<ProjectFile>, _: u32| mem(t);
    let repo = Repo {
        root: &dir.0,
        reader: &read,
        env: ProjectEnv {
            units,
            ..project_env(&dir.0)
        },
    };
    let report = run_project_in(&routes, &ctx, o, &repo).await;
    let ci_text = std::fs::read_to_string(dir.0.join(CI)).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.0.join("values.yaml")).unwrap(),
        other_text
    );
    (report, ci_text, fakes)
}

#[tokio::test]
async fn foreign_files_are_not_run_files_of_the_pass() {
    let pinned = S3.replace(
        "\"1.2.0\"",
        &format!("\"1.2.0@{}\"", digest("teama/app:1.2.0")),
    );
    let (report, ci_text, fakes) = foreign_run("m1", 0, None).await;
    assert_eq!(ci_text, pinned, "{report:?}");
    assert_eq!(report.orphans, [], "{report:?}");
    let asked: Vec<String> = (fakes.registry.received_requests().await.unwrap().iter())
        .map(|r| r.url.path().to_string())
        .filter(|p| p.contains("foreign") || p.contains("lit"))
        .collect();
    assert_eq!(asked, Vec::<String>::new());
    // The budget: S3 fits 60 000 units, 20 KB of foreign bytes would not.
    let (report, ci_text, _) = foreign_run("m1-units", 20_000, Some(60_000)).await;
    assert_eq!(ci_text, pinned, "{report:?}");
}

/// F1 (X1 lane): `$IMG` fails in both models with a reason that quotes the
/// include ref (`include <ref> is not read (no local copy; api-includes =
/// false)`). An edit
/// of that ref changes only the reason, so the post-check (D399) must not
/// count the failed use as changed: the include and the literal image are
/// written as per file, the failed use keeps its `skipped` row.
async fn f1_failed_use_beside_include_edit(test: &str, include: &str) {
    let fakes = start_fakes().await;
    let text = format!("include:\n{include}build:\n  image: $IMG\ntest:\n  image: python:3.12\n");
    let files = [(CI, text.as_str())];
    let (per_file, want) = run(&fakes, &format!("{test}-file"), &files, false, false).await;
    let (report, texts) = pass(&fakes, test, &files).await;
    assert_ne!(
        want[0], text,
        "{test}: the per-file path writes: {per_file:?}"
    );
    assert_eq!(texts, want, "{test}: {report:?}");
    let unresolved = report
        .results
        .iter()
        .filter(|r| r.status == Status::Unresolved);
    assert_eq!(unresolved.count(), 0, "{test}: {report:?}");
    let failed = report
        .results
        .iter()
        .find(|r| r.line == 4 + include.lines().count() - 1);
    let failed = failed.unwrap_or_else(|| panic!("{test}: no $IMG row: {report:?}"));
    assert_eq!(failed.status, Status::Skipped, "{test}: {failed:?}");
    let reason = failed.reason.as_deref().unwrap_or_default();
    assert!(reason.contains("is not read"), "{test}: {reason}");
}

/// F1: the component's first pin.
#[tokio::test]
async fn f1_component_pin_beside_failed_use() {
    let include = "  - component: gitlab.com/g/p/c@1.0.0\n";
    f1_failed_use_beside_include_edit("f1-component", include).await;
}

/// F1: a project include's tag ref pinned.
#[tokio::test]
async fn f1_project_ref_pin_beside_failed_use() {
    let include = "  - project: g/p\n    ref: v1.2.3\n    file: /t.yml\n";
    f1_failed_use_beside_include_edit("f1-project", include).await;
}

/// F1: a commit recorded as `# main` re-pinned to main's commit.
#[tokio::test]
async fn f1_commit_repin_beside_failed_use() {
    let sha = fake_hex("f1-old-commit", 40);
    let include = format!("  - project: g/p\n    ref: {sha}  # main\n    file: /t.yml\n");
    f1_failed_use_beside_include_edit("f1-repin", &include).await;
}

/// F2 (row 50, VD13; library twin of the binary test of the same name):
/// `app:$V-alpine` under `--update` with a newer `-alpine` tag. The tag
/// spans `$V` and `-alpine`, so the update is not offered: the current tag
/// is pinned at the use site, as without `--update`; one row `pinned`, no
/// reason.
#[tokio::test]
async fn row50_update_spanning_parts_pins_only() {
    let fakes = start_fakes().await;
    let tags = serde_json::json!({ "tags": ["1.2.0-alpine", "1.3.0-alpine", "1.3.0"] });
    wiremock::Mock::given(wiremock::matchers::path("/v2/teama/app/tags/list"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(tags))
        .with_priority(1)
        .mount(&fakes.registry)
        .await;
    let ci = "variables:\n  V: \"1.2.0\"\na:\n  image: ghcr.io/teama/app:$V-alpine\n";
    let (report, texts) = run(&fakes, "row50", &[(CI, ci)], true, true).await;
    assert_eq!(states(&report), [(CI, 4, Status::Pinned)], "{report:?}");
    assert_eq!(report.results[0].reason, None, "{report:?}");
    let pinned = format!("$V-alpine@{}", digest("teama/app:1.2.0-alpine"));
    assert_eq!(texts, [ci.replace("$V-alpine", &pinned)]);
}
