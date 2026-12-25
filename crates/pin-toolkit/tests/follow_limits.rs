//! A4 (V1e1a.T41; `docs/plans/v1e1a-follow-api.md` §G.3, §E): the follow
//! phase's limits through the binary — 150 requests per pass in include
//! order, one summary warning, completion-order independence, one read per
//! file, the pass concurrency and a deep chain of large files.
//!
//! The stub is a small HTTP server of its own (not wiremock): the Files API
//! answers after a per-file delay and the server counts the requests in
//! flight. Every run calls `assert_no_marker` (D502, §G.1b): each followed
//! body defines `UNUSED` with the marker, which no lookup sends.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pin_core::oci::manifest_digest;
use pin_core::run::ResolverEnv;
use pin_core::test_clock::{CpuBound, thread_cpu};
use pin_core::yaml::take_parsed;
use support::{Run, STUB_GITLAB, STUB_HOSTS, Scratch, assert_no_marker, group, run_group, write};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Parser passes over one followed file.
const PASSES: usize = 8;
const PROJECT: &str = "teama/ci-lib";
const FILES_API: &str = "/gitlab/projects/teama%2Fci-lib/repository/files/";
/// The marker rides in a value no lookup sends.
const UNUSED: &str = "variables:\n  UNUSED: \"glpat-secret::never-sent\"\n";

/// The run file: it defines `TAG`, reads it in `app`, and includes `files`.
fn app(includes: &str) -> String {
    format!(
        "include:\n{includes}variables:\n  TAG: \"1.0\"\napp:\n  image: registry.example.com/teama/app:$TAG\n"
    )
}

/// `- project: teama/ci-lib` entries for `names` (one file each).
fn project_includes(names: &[String]) -> String {
    names
        .iter()
        .map(|n| format!("  - project: {PROJECT}\n    file: {n}\n"))
        .collect()
}

/// `f001.yml`, `f002.yml`, … `f<count>.yml`.
fn names(count: usize) -> Vec<String> {
    (1..=count).map(|i| format!("f{i:03}.yml")).collect()
}

/// The followed body of a leaf file.
fn leaf(name: &str) -> String {
    format!(
        "{UNUSED}job-{}:\n  script:\n    - echo {name}\n",
        &name[..name.len() - 4]
    )
}

/// What the stub saw.
struct Seen {
    /// Files API `file?query` in arrival order.
    api: Vec<String>,
    /// Most Files API requests in flight at once.
    peak: usize,
}

struct State {
    bodies: BTreeMap<String, String>,
    delay: Box<dyn Fn(&str) -> u64 + Send + Sync>,
    api: Mutex<Vec<String>>,
    other: Mutex<Vec<String>>,
    now: AtomicUsize,
    peak: AtomicUsize,
}

async fn handle(mut sock: TcpStream, st: Arc<State>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match sock.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut line = head.lines().next().unwrap_or_default().split(' ');
    let (method, target) = (line.next().unwrap_or(""), line.next().unwrap_or(""));
    let path = target.split('?').next().unwrap_or("");
    let (code, extra, body) = if let Some(rest) = target.strip_prefix(FILES_API) {
        let file = rest.split("/raw").next().unwrap_or("").replace("%2F", "/");
        st.api.lock().unwrap().push(rest.to_string());
        let now = st.now.fetch_add(1, Ordering::SeqCst) + 1;
        st.peak.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis((st.delay)(&file))).await;
        st.now.fetch_sub(1, Ordering::SeqCst);
        match st.bodies.get(&file) {
            Some(b) => ("200 OK", String::new(), b.clone()),
            None => ("404 Not Found", String::new(), String::new()),
        }
    } else {
        st.other.lock().unwrap().push(format!("{method} {path}"));
        let manifest = path.strip_prefix("/h/").and_then(|r| r.split_once("/v2/"));
        match manifest.and_then(|(host, r)| Some((host, r.split_once("/manifests/")?))) {
            Some((host, (repo, tag))) => {
                let digest = manifest_digest(format!("{host}/{repo}:{tag}").as_bytes());
                (
                    "200 OK",
                    format!("docker-content-digest: {digest}\r\n"),
                    String::new(),
                )
            }
            None => ("404 Not Found", String::new(), String::new()),
        }
    };
    let body = if method == "HEAD" { "" } else { body.as_str() };
    let reply = format!(
        "HTTP/1.1 {code}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(reply.as_bytes()).await;
    let _ = sock.shutdown().await;
}

/// Runs `argv` over `run_files` against the stub serving `bodies` (file →
/// text of `teama/ci-lib`) after `delay(file)` ms.
async fn run_lab(
    name: &str,
    run_files: &[(&str, &str)],
    repos: &[&str],
    bodies: BTreeMap<String, String>,
    delay: impl Fn(&str) -> u64 + Send + Sync + 'static,
    argv: &[&str],
) -> (Run, Seen) {
    let root = Scratch(group(&format!("lim-{name}")));
    let home = Scratch(group(&format!("lim-home-{name}")));
    for (rel, text) in run_files {
        write(&root, rel, text);
    }
    for r in repos {
        std::fs::create_dir_all(root.join(r).join(".git")).unwrap();
    }
    let h = home.to_str().unwrap();
    let (config, state) = (format!("{h}/config"), format!("{h}/state"));
    let vars = [
        ("HOME", h),
        ("XDG_CONFIG_HOME", config.as_str()),
        ("XDG_STATE_HOME", state.as_str()),
    ];
    let st = Arc::new(State {
        bodies,
        delay: Box::new(delay),
        api: Mutex::default(),
        other: Mutex::default(),
        now: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    let serving = st.clone();
    let server = tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(handle(sock, serving.clone()));
        }
    });
    let tune = move |env: &mut ResolverEnv| {
        for host in STUB_HOSTS {
            env.base_urls
                .registry
                .insert(host.to_string(), format!("{uri}/h/{host}"));
        }
        env.base_urls.hub = Some(format!("{uri}/hub"));
        for host in STUB_GITLAB {
            env.base_urls
                .gitlab
                .insert(host.to_string(), format!("{uri}/gitlab"));
        }
    };
    let out = run_group(&root, argv, &vars, tune).await;
    server.abort();
    let seen = Seen {
        api: st.api.lock().unwrap().clone(),
        peak: st.peak.load(Ordering::SeqCst),
    };
    let mut requests: Vec<String> = st.other.lock().unwrap().clone();
    requests.extend(seen.api.iter().map(|r| format!("GET {FILES_API}{r}")));
    requests.sort();
    let mut files_api: Vec<String> = seen.api.iter().map(|r| format!("{FILES_API}{r}")).collect();
    files_api.sort();
    let mut files = BTreeMap::new();
    for dir in [&*root, &*home] {
        collect(dir, dir, &mut files);
    }
    let run = Run {
        out,
        requests,
        files_api,
        files,
    };
    assert_no_marker(&run);
    (run, seen)
}

fn collect(base: &std::path::Path, dir: &std::path::Path, into: &mut BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != ".git") {
                collect(base, &p, into);
            }
        } else {
            let rel = p.strip_prefix(base).unwrap().display().to_string();
            into.insert(
                rel,
                String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into(),
            );
        }
    }
}

fn argv<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    [
        "pin-toolkit",
        "-v",
        "--gitlab-host",
        "gitlab.example.com",
        "--api-includes",
    ]
    .iter()
    .chain(extra)
    .copied()
    .collect()
}

/// The warning lines of a run's stderr.
fn warnings(run: &Run) -> Vec<&str> {
    let all = run.out.stderr.lines();
    all.filter(|l| l.starts_with("pin-toolkit: warning: "))
        .collect()
}

/// The limit summary of `n` unread includes, the first named `first`.
fn summary(n: usize, first: &str) -> String {
    format!(
        "pin-toolkit: warning: include limit 150 reached: {n} include(s) not read, first {first}"
    )
}

/// `n` bodies of leaf files named `names`.
fn leaves(names: &[String]) -> BTreeMap<String, String> {
    names.iter().map(|n| (n.clone(), leaf(n))).collect()
}

/// VD43, VD45 (D504): 151 included files → 150 requests (the first 150 in
/// include order) and one warning naming the 151st.
#[tokio::test(flavor = "multi_thread")]
async fn limit_150() {
    let all = names(151);
    let ci = app(&project_includes(&all));
    let files = [(".gitlab-ci.yml", ci.as_str())];
    let (run, seen) = run_lab("limit", &files, &[], leaves(&all), |_| 0, &argv(&[])).await;
    assert_no_marker(&run);
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert_eq!(seen.api.len(), 150, "{:?}", seen.api);
    let want: Vec<String> = all[..150]
        .iter()
        .map(|n| format!("{FILES_API}{n}/raw?ref=HEAD"))
        .collect();
    assert_eq!(run.files_api, want);
    assert_eq!(warnings(&run), [summary(1, "teama/ci-lib:f151.yml")]);
}

/// 151 files, run twice with opposite latencies; and 3 files that each
/// name 60 `local:` files (183 includes, round 2 is cut at the limit).
fn corpus_flat() -> (String, BTreeMap<String, String>) {
    let all = names(151);
    (app(&project_includes(&all)), leaves(&all))
}

fn corpus_fan() -> (String, BTreeMap<String, String>) {
    let tops: Vec<String> = (1..=3).map(|i| format!("g{i}.yml")).collect();
    let mut bodies = BTreeMap::new();
    for (g, top) in tops.iter().enumerate() {
        let kids: Vec<String> = (1..=60).map(|i| format!("k{g}{i:02}.yml")).collect();
        let locals: String = kids.iter().map(|k| format!("  - local: /{k}\n")).collect();
        bodies.insert(top.clone(), format!("include:\n{locals}{UNUSED}"));
        bodies.extend(leaves(&kids));
    }
    (app(&project_includes(&tops)), bodies)
}

/// The index in a file name (`f007.yml` → 7, `k102.yml` → 102).
fn index(file: &str) -> u64 {
    file.trim_end_matches(".yml")[1..].parse().unwrap()
}

/// VD43, S10: the same corpus under two opposite latency orders gives
/// byte-equal outputs and equal request sets (the limit does not depend on
/// which fetch completes first).
#[tokio::test(flavor = "multi_thread")]
async fn latency_orders_equal() {
    for (label, (ci, bodies)) in [("flat", corpus_flat()), ("fan", corpus_fan())] {
        let files = [(".gitlab-ci.yml", ci.as_str())];
        let slow_first = |f: &str| (index(f) * 7 % 11) * 3;
        let slow_last = |f: &str| (10 - index(f) * 7 % 11) * 3;
        let a = run_lab(
            &format!("lat-a-{label}"),
            &files,
            &[],
            bodies.clone(),
            slow_first,
            &argv(&[]),
        )
        .await;
        let b = run_lab(
            &format!("lat-b-{label}"),
            &files,
            &[],
            bodies,
            slow_last,
            &argv(&[]),
        )
        .await;
        let (a, b) = (a.0, b.0);
        assert_no_marker(&a);
        assert_no_marker(&b);
        assert_eq!(a.out.code, b.out.code, "{label}");
        assert_eq!(a.out.stdout, b.out.stdout, "{label}");
        assert_eq!(a.out.stderr, b.out.stderr, "{label}");
        assert_eq!(a.files_api, b.files_api, "{label}");
        assert_eq!(a.requests, b.requests, "{label}");
        assert_eq!(a.files_api.len(), 150, "{label}: {:?}", a.files_api.len());
        assert_eq!(warnings(&a).len(), 1, "{label}: {:?}", warnings(&a));
    }
}

/// VD43, S10, D505: a followed file with 10 000 `local:` entries → 150
/// requests (itself and the first 149) and one warning.
#[tokio::test(flavor = "multi_thread")]
async fn nested_10000_one_warning() {
    let locals: String = (1..=10_000)
        .map(|i| format!("  - local: /n{i:05}.yml\n"))
        .collect();
    let mut bodies = leaves(
        &(1..=200)
            .map(|i| format!("n{i:05}.yml"))
            .collect::<Vec<_>>(),
    );
    bodies.insert("f001.yml".into(), format!("include:\n{locals}{UNUSED}"));
    let ci = app(&project_includes(&names(1)));
    let files = [(".gitlab-ci.yml", ci.as_str())];
    let (run, seen) = run_lab("nested", &files, &[], bodies, |_| 0, &argv(&[])).await;
    assert_no_marker(&run);
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert_eq!(seen.api.len(), 150, "{}", seen.api.len());
    // The first 149 entries are read, the first that is not is n00150; no
    // entry after the 152nd is counted (D701).
    let told = summary(3, "teama/ci-lib:n00150.yml").replace("3 include", "at least 3 include");
    assert_eq!(warnings(&run), [told]);
}

/// VD43, D462: one file named by several includes — twice in the run file
/// and once from a followed file — is one request; and one request for two
/// projects of the same run that name it.
#[tokio::test(flavor = "multi_thread")]
async fn one_file_named_twice_one_request() {
    let twice = project_includes(&[
        "shared.yml".to_string(),
        "shared.yml".to_string(),
        "f001.yml".to_string(),
    ]);
    let ci = app(&twice);
    let nested = format!(
        "include:\n  - local: /shared.yml\n  - project: {PROJECT}\n    file: shared.yml\n{UNUSED}"
    );
    let bodies: BTreeMap<String, String> = [
        ("shared.yml".to_string(), leaf("shared.yml")),
        ("f001.yml".to_string(), nested),
    ]
    .into();
    let files = [(".gitlab-ci.yml", ci.as_str())];
    let (run, _) = run_lab("memo", &files, &[], bodies.clone(), |_| 0, &argv(&[])).await;
    assert_no_marker(&run);
    let shared = format!("{FILES_API}shared.yml/raw?ref=HEAD");
    assert_eq!(
        run.files_api.iter().filter(|r| **r == shared).count(),
        1,
        "{:?}",
        run.files_api
    );
    assert_eq!(run.files_api.len(), 2, "{:?}", run.files_api);
    // Two projects of one run, each including the same files.
    let one = app(&project_includes(&["shared.yml".to_string()]));
    let two = [
        ("p1/.gitlab-ci.yml", one.as_str()),
        ("p2/.gitlab-ci.yml", one.as_str()),
    ];
    let (run, _) = run_lab("memo2", &two, &["p1", "p2"], bodies, |_| 0, &argv(&[])).await;
    assert_no_marker(&run);
    assert_eq!(run.files_api, [shared], "{:?}", run.requests);
}

/// VD15: with a delayed stub at most `concurrency` Files API reads are in
/// flight, and the setting is what bounds them.
#[tokio::test(flavor = "multi_thread")]
async fn in_flight_within_concurrency() {
    let all = names(20);
    let ci = app(&project_includes(&all));
    let files = [(".gitlab-ci.yml", ci.as_str())];
    let mut peaks = Vec::new();
    for c in ["1", "2", "4"] {
        let flags = ["--concurrency", c];
        let (run, seen) = run_lab(
            &format!("conc{c}"),
            &files,
            &[],
            leaves(&all),
            |_| 40,
            &argv(&flags),
        )
        .await;
        assert_no_marker(&run);
        assert_eq!(run.files_api.len(), 20, "c={c}");
        let limit: usize = c.parse().unwrap();
        assert!(seen.peak <= limit, "c={c}: {} in flight", seen.peak);
        peaks.push(seen.peak);
    }
    assert_eq!(peaks[0], 1, "{peaks:?}");
    assert!(
        peaks[2] > peaks[0],
        "concurrency 4 made no parallel read: {peaks:?}"
    );
}

/// A chain of 150 nested 64 KiB files run through the lab: the run, its
/// file names and the bytes of all bodies.
async fn run_chain(name: &str) -> (Run, Vec<String>, usize) {
    let all: Vec<String> = (1..=150).map(|i| format!("c{i:03}.yml")).collect();
    let mut bodies = BTreeMap::new();
    for (i, n) in all.iter().enumerate() {
        let next = all.get(i + 1).map_or(String::new(), |next| {
            format!("include:\n  - local: /{next}\n")
        });
        let mut text = format!("{next}{UNUSED}");
        let pad = "# ................................................................\n";
        while text.len() + pad.len() <= 64 * 1024 {
            text.push_str(pad);
        }
        bodies.insert(n.clone(), text);
    }
    assert!(bodies.values().all(|b| b.len() > 64 * 1024 - 100));
    let bytes = bodies.values().map(String::len).sum();
    let ci = app(&project_includes(&all[..1]));
    let files = [(".gitlab-ci.yml", ci.as_str())];
    let (run, _) = run_lab(name, &files, &[], bodies, |_| 0, &argv(&[])).await;
    assert_no_marker(&run);
    (run, all, bytes)
}

/// D461, D506: the chain is 150 requests, each file once, no warning, and each
/// file is parsed a fixed number of times. The count is of the parser's
/// characters on this thread (the run does not spawn), not a clock.
#[tokio::test(flavor = "multi_thread")]
async fn chain_of_150_large_files() {
    take_parsed();
    let (run, all, bytes) = run_chain("chain").await;
    let parsed = take_parsed();
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    let want: Vec<String> = all
        .iter()
        .map(|n| format!("{FILES_API}{n}/raw?ref=HEAD"))
        .collect();
    assert_eq!(run.files_api, want);
    assert_eq!(warnings(&run), Vec::<&str>::new());
    println!(
        "CHAIN parsed {parsed} of {bytes}: {:.2}",
        parsed as f64 / bytes as f64
    );
    assert!(parsed >= bytes, "{parsed} of {bytes}");
    assert!(parsed <= PASSES * bytes, "{parsed} of {bytes}");
}

/// The chain's speed outside the parser too: 5 s of this thread's CPU.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "release"]
async fn chain_of_150_large_files_cpu_time() {
    let mut bound = CpuBound::new("chain of 150 files", 5.0);
    while bound.again() {
        let start = thread_cpu();
        let (run, _, _) = run_chain("chain-cpu").await;
        let secs = thread_cpu() - start;
        println!("CHAIN {secs:.2} s CPU");
        assert_eq!(run.out.code, 0, "{}", run.out.stderr);
        bound.took(secs);
    }
    bound.check();
}
