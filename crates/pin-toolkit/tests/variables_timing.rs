//! CI variables at the binary level (V1d-2b): the time a run with the
//! project pass takes on a large config (D408).
#![cfg(all(unix, feature = "gitlab-ci"))]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::time::Instant;

use common::{Fakes, start_fakes};
use pin_core::run::ResolverEnv;
use support::{ANYWAY_ALL, Scratch, fakes, group, run_group};

/// The §G.4 extends-heavy config of `budget_memory.rs` (12 000 jobs over 20
/// included files, about 2 MB), with `USES` jobs whose `image:` is
/// `$IMG_<n>` (globals `IMG_<n>`): the 200 variable uses of V1d2b.T34.
const JOBS: usize = 12_000;
const PARTS: usize = 20;
const USES: usize = 200;

/// The files of the config: `(path, text)`, the main file first.
fn config() -> Vec<(String, String)> {
    let globals: String = (0..60)
        .map(|i| format!("  G{i}: \"value-{i}\"\n"))
        .collect();
    let imgs: String = (0..USES)
        .map(|i| format!("  IMG_{i}: \"ghcr.io/o/app{i}:1.0\"\n"))
        .collect();
    let rules: String = (0..35)
        .map(|i| format!("    - if: '$CI_COMMIT_BRANCH == \"b{i}\"'\n      when: on_success\n"))
        .collect();
    let bvars: String = (0..20).map(|i| format!("    B{i}: \"b-{i}\"\n")).collect();
    let incs: String = (0..PARTS)
        .map(|k| format!("  - local: ci/p{k}.yml\n"))
        .collect();
    let main = format!(
        "variables:\n{globals}{imgs}  REG: registry.example.com/g\n  TAG: \"1.2.3\"\n\
         .rules-a:\n  rules:\n{rules}.base:\n  image: $REG/base:$TAG\n  before_script: [echo a, echo b]\n  \
         cache: {{key: k, paths: [.cache/]}}\n  artifacts: {{paths: [out/], expire_in: 1 week}}\n  variables:\n{bvars}\
         include:\n{incs}"
    );
    let per = JOBS / PARTS;
    let mut files = vec![(".gitlab-ci.yml".to_string(), main)];
    for k in 0..PARTS {
        let mut body = String::new();
        for j in 0..per {
            let u = k * per + j;
            let image = if u < USES {
                format!("  image: $IMG_{u}\n")
            } else {
                String::new()
            };
            body += &format!(
                "job{k}_{j}:\n  extends: [.base, .rules-a]\n{image}  variables:\n    J1: \"$G{}\"\n    J2: x-{j}\n    J3: y\n  \
                 script:\n    - echo $J1\n    - make build\n    - make test\n    - echo done\n",
                j % 60
            );
        }
        files.push((format!("ci/p{k}.yml"), body));
    }
    files
}

/// `pin-toolkit` against the fakes, as `drift.rs` (the hosts the config
/// uses map to the fake registry; GitLab to the fake GitLab).
fn tune(f: &Fakes) -> impl FnOnce(&mut ResolverEnv) {
    let (registry, gitlab) = (f.registry.uri(), f.gitlab.uri());
    move |env| {
        for host in ["quay.io", "registry.example.com"] {
            env.base_urls
                .registry
                .insert(host.to_string(), registry.clone());
        }
        fakes(registry, gitlab)(env)
    }
}

/// The 300-job corpus of V1d3.T40 (`anyway_dense_dissolving_within_budget`):
/// one file, job `k` with `image: ghcr.io/o/app-<k>:$TAG`; the even jobs
/// override `TAG` (case A fires for every group that dissolves).
const DENSE: usize = 300;

fn dense_config() -> Vec<(String, String)> {
    let mut main = String::from("variables:\n  TAG: \"1.0\"\n");
    for k in 0..DENSE {
        main += &format!("job{k}:\n  image: ghcr.io/o/app-{k}:$TAG\n");
        if k % 2 == 0 {
            main += &format!("  variables:\n    TAG: \"2.{k}\"\n");
        }
        main += &format!("  script:\n    - echo {k}\n");
    }
    vec![(".gitlab-ci.yml".to_string(), main)]
}

/// Writes `files` under a fresh project, runs `--check` with `config_toml`
/// (the repository config, `ANYWAY_ALL` or nothing) and returns the wall
/// seconds and the output. Prints the `TIMING` line the reports quote.
async fn timed_check(
    name: &str,
    files: Vec<(String, String)>,
    config_toml: &str,
) -> (f64, pin_toolkit::Output) {
    let f = start_fakes().await;
    let root = Scratch(group(name));
    let home = Scratch(group(&format!("{name}-home")));
    std::fs::create_dir_all(root.join("p").join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join("p").join(&rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if !config_toml.is_empty() {
        let path = root.join("p").join(".pin-toolkit.toml");
        std::fs::write(path, format!("version = 1\n{config_toml}")).unwrap();
    }
    let h = home.to_str().unwrap();
    let vars = [
        ("HOME", h.to_string()),
        ("XDG_CONFIG_HOME", format!("{h}/config")),
        ("XDG_STATE_HOME", format!("{h}/state")),
    ];
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let start = Instant::now();
    let out = run_group(&root, &["pin-toolkit", "--check"], &vars, tune(&f)).await;
    let secs = start.elapsed().as_secs_f64();
    println!("TIMING {name}: {secs:.2} s, exit {}", out.code);
    (secs, out)
}

/// The rows of `stdout` that pin a use (`  pinned  ` lines).
fn pinned_rows(stdout: &str) -> usize {
    stdout.lines().filter(|l| l.contains("  pinned  ")).count()
}

/// V1d2b.T34 (D408): the wall time of `--check` over the 2 MB config with
/// 200 variable uses, in release, ≤ 5 s on this machine. The run must pin
/// the 200 definitions (a budget that exceeds would pin none and be fast).
#[tokio::test]
#[ignore = "release"]
async fn pass_timing_large_config() {
    let (secs, out) = timed_check("timing-large", config(), "").await;
    assert!(!out.stdout.contains("exceeds its limit"), "{}", out.stdout);
    let pinned = pinned_rows(&out.stdout);
    assert!(pinned >= USES, "{pinned} pinned rows: {}", out.stdout);
    assert!(secs <= 5.0, "{secs:.2} s");
}

/// V1d3.T40: the same 2 MB corpus with every resolve-anyway case on
/// (`ANYWAY_ALL`): the same ≤ 5 s bound as the keys-off test.
#[tokio::test]
#[ignore = "release"]
async fn anyway_all_keys_within_budget() {
    let (secs, out) = timed_check("timing-anyway-all", config(), ANYWAY_ALL).await;
    assert!(!out.stdout.contains("exceeds its limit"), "{}", out.stdout);
    assert!(secs <= 5.0, "{secs:.2} s: {}", out.stdout);
}

/// V1d3.T40: a generated corpus whose groups dissolve (every `TAG` group is
/// dissolvable under `ANYWAY_ALL`; the rows pin the 300 uses), same bound.
#[tokio::test]
#[ignore = "release"]
async fn anyway_dense_dissolving_within_budget() {
    let (secs, out) = timed_check("timing-anyway-dense", dense_config(), ANYWAY_ALL).await;
    assert!(!out.stdout.contains("exceeds its limit"), "{}", out.stdout);
    let pinned = pinned_rows(&out.stdout);
    assert!(pinned >= DENSE, "{pinned} pinned rows: {}", out.stdout);
    assert!(secs <= 5.0, "{secs:.2} s");
}
