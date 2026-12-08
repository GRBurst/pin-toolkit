//! The binary-level harness of the wrong-digest family tests (V1d-3 Lanes
//! X1, X2, §G.2): one run of `pin-toolkit gitlab-ci --json` over a scratch
//! repository with the §G.3 lane control, against the registry and GitLab
//! fakes, and the per-cell assertions (exact rows, exact bytes, no wrong
//! digest with every reader, exit code).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use pin_core::run::ResolverEnv;
use pin_toolkit::Output;
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use crate::common;
use crate::support::{
    self, ANYWAY_ALL, PASS_HOSTS, check_no_wrong_digest, comments_added, ctl_anyway, digest_of,
};

pub const CI: &str = ".gitlab-ci.yml";
pub const CONFIG: &str = ".pin-toolkit.toml";
pub const MODES: [(&str, &[&str]); 2] = [("default", &[]), ("no_variables", &["--no-variables"])];
/// Every run's GitLab host (project includes resolve against the fake).
pub const HOSTS: &str = "[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.com\"]\n";

/// The registry fake: [`digest_of`] for every manifest, where each
/// `(tag, of)` alias serves `of`'s digest; else 404.
struct Registry {
    aliases: Vec<(String, String)>,
}

impl Respond for Registry {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let path = req.url.path();
        let found = path.strip_prefix("/h/").and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            let tag = (self.aliases.iter())
                .find_map(|(t, of)| (t == tag).then_some(of.as_str()))
                .unwrap_or(tag);
            Some(digest_of(&format!("{host}/{repo}:{tag}")))
        });
        match found {
            Some(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            None => ResponseTemplate::new(404),
        }
    }
}

/// One run: the files before and after, the output, and the path of every
/// manifest request the registry fake received, in order
/// (`/h/<host>/v2/<repo>/manifests/<tag>`).
pub struct Ran {
    pub before: BTreeMap<String, String>,
    pub after: BTreeMap<String, String>,
    pub out: Output,
    pub requests: Vec<String>,
}

/// `pin-toolkit gitlab-ci --json <mode> <extra>` over `files`, the lane
/// control's file and a repository config (`version = 1`, the GitLab host,
/// `config`, and with `anyway` every A–C key on), against the registry
/// fake (`aliases`) and the GitLab fake of `tests/common`.
pub fn run(
    files: &[(&str, &str)],
    config: &str,
    anyway: bool,
    mode: &[&str],
    extra: &[&str],
) -> Ran {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let n = RUNS.fetch_add(1, Ordering::SeqCst);
    let root = support::scratch_repo(&format!("fam-{n}"));
    let table = if anyway { ANYWAY_ALL } else { "" };
    let config = format!("version = 1\n{HOSTS}{config}{table}");
    let ctl = ctl_anyway();
    let mut before: BTreeMap<String, String> = (files.iter())
        .map(|(f, t)| (f.to_string(), t.to_string()))
        .collect();
    before.insert(ctl.file.0.to_string(), ctl.file.1.to_string());
    for (f, t) in &before {
        support::write(&root, f, t);
    }
    support::write(&root, CONFIG, &config);
    support::origin(&root, "https://gitlab.com/Group/app.git");
    let argv: Vec<&str> = (["pin-toolkit", "gitlab-ci", "--json"].into_iter())
        .chain(mode.iter().copied())
        .chain(extra.iter().copied())
        .collect();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let out = rt.block_on(async {
        let fakes = common::start_fakes().await;
        let registry = MockServer::start().await;
        Mock::given(path_regex(r"^/h/.+$"))
            .respond_with(Registry {
                aliases: Vec::new(),
            })
            .mount(&registry)
            .await;
        let (uri, gitlab) = (registry.uri(), fakes.gitlab.uri());
        let tune = move |env: &mut ResolverEnv| {
            for host in PASS_HOSTS {
                let base = format!("{uri}/h/{host}");
                env.base_urls.registry.insert(host.to_string(), base);
            }
            env.base_urls
                .gitlab
                .insert("gitlab.com".to_string(), gitlab);
        };
        let out = support::run_tuned(&root, &argv, &[], tune).await;
        let got = registry.received_requests().await.unwrap_or_default();
        let requests = got.iter().map(|r| r.url.path().to_string()).collect();
        (out, requests)
    });
    let (out, requests) = out;
    let after = (before.keys())
        .map(|f| (f.clone(), std::fs::read_to_string(root.join(f)).unwrap()))
        .collect();
    Ran {
        before,
        after,
        out,
        requests,
    }
}

impl Ran {
    /// Every JSON row outside the lane control's file, as `<file>:<line>
    /// <kind> <status>[ (<reason>)][ anyway <keys>]`, in output order.
    pub fn rows(&self) -> Vec<String> {
        let v: serde_json::Value = serde_json::from_str(&self.out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}{}", self.out.stdout, self.out.stderr));
        let s = |v: &serde_json::Value| v.as_str().unwrap_or("-").to_string();
        let ctl = ctl_anyway().file.0;
        (v["results"].as_array().expect("results").iter())
            .filter(|r| r["file"] != ctl)
            .map(|r| {
                let mut row = format!(
                    "{}:{} {} {}",
                    s(&r["file"]),
                    r["line"],
                    s(&r["kind"]),
                    s(&r["status"])
                );
                if let Some(why) = r["reason"].as_str() {
                    row.push_str(&format!(" ({why})"));
                }
                if let Some(keys) = r["resolved_anyway"].as_array() {
                    let keys: Vec<String> = keys.iter().map(s).collect();
                    row.push_str(&format!(" anyway {}", keys.join(",")));
                }
                row
            })
            .collect()
    }

    /// The changed lines of every file: `<file>:<line>: <before> -> <after>`.
    pub fn changed(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (f, old) in &self.before {
            let new = &self.after[f];
            for (i, (o, n)) in old.split('\n').zip(new.split('\n')).enumerate() {
                if o != n {
                    out.push(format!("{f}:{}: {o:?} -> {n:?}", i + 1));
                }
            }
        }
        out
    }

    pub fn report(&self) -> String {
        format!(
            "code {}\nrows:\n  {}\nchanged:\n  {}\nstderr:\n{}",
            self.out.code,
            self.rows().join("\n  "),
            self.changed().join("\n  "),
            self.out.stderr
        )
    }
}

/// `reg.example.com/<repo>:<tag>`.
pub fn img(repo: &str, tag: &str) -> String {
    format!("reg.example.com/{repo}:{tag}")
}

/// The digest the registry fake serves for `reg.example.com/<repo>:<tag>`.
pub fn dg(repo: &str, tag: &str) -> String {
    digest_of(&img(repo, tag))
}

/// One edit a cell expects: `from` (found once in `file`) becomes `to`;
/// `image` when it adds an image digest (D407 checks it), else a commit.
pub struct Edit {
    pub file: &'static str,
    pub from: String,
    pub to: String,
    pub image: bool,
}

/// An image edit.
pub fn edit(file: &'static str, from: &str, to: &str) -> Edit {
    let (from, to, image) = (from.to_string(), to.to_string(), true);
    Edit {
        file,
        from,
        to,
        image,
    }
}

/// What a cell expects of one run in one mode.
pub struct Expect {
    /// Every row outside the lane control ([`Ran::rows`]), in order.
    pub rows: Vec<String>,
    /// `before` with these edits is `after` (the lane control aside).
    pub edits: Vec<Edit>,
    /// `(file, line, references)`: every reader of each line the shape
    /// may change (D407; a line read differently is never written).
    pub readers: Vec<(&'static str, usize, Vec<String>)>,
}

/// An expectation with nothing written.
pub fn rows_only(rows: &[&str], readers: Vec<(&'static str, usize, Vec<String>)>) -> Expect {
    Expect {
        rows: rows.iter().map(|r| r.to_string()).collect(),
        edits: Vec::new(),
        readers,
    }
}

/// Asserts `want` on `r`, a run with every A–C key on in `mode`: the exact
/// rows; the exact bytes, with the §G.3 lane control pinned at its use
/// sites in default mode (unchanged with `--no-variables`); no wrong
/// digest with every listed reader (D407); exit 1 iff a row is
/// unresolved.
pub fn check_cell(what: &str, r: &Ran, mode: &str, want: &Expect) -> Option<String> {
    let mut failed = Vec::new();
    if r.rows() != want.rows {
        failed.push(format!("rows: want {:#?}", want.rows));
    }
    let mut after = r.before.clone();
    for e in &want.edits {
        let text = after.get_mut(e.file).expect("edited file");
        assert_eq!(text.matches(&e.from).count(), 1, "{what}: {:?}", e.from);
        *text = text.replacen(&e.from, &e.to, 1);
    }
    let ctl = ctl_anyway();
    if mode == "default" {
        after.insert(ctl.file.0.to_string(), ctl.pinned);
    }
    if r.after != after {
        failed.push(format!("bytes: want {after:#?}"));
    }
    let mut images = r.after.clone();
    for e in want.edits.iter().filter(|e| !e.image) {
        let text = images.get_mut(e.file).expect("edited file");
        *text = text.replacen(&e.to, &e.from, 1);
    }
    let ctl_readers = [(4, img("ctl-a", "1.0")), (6, img("ctl-b", "1.0"))];
    let readers: Vec<(&str, usize, Vec<&str>)> = (want.readers.iter())
        .map(|(f, l, refs)| (*f, *l, refs.iter().map(String::as_str).collect()))
        .chain(
            ctl_readers
                .iter()
                .map(|(l, x)| (ctl.file.0, *l, vec![x.as_str()])),
        )
        .collect();
    let readers: Vec<(&str, usize, &[&str])> = (readers.iter())
        .map(|(f, l, refs)| (*f, *l, &refs[..]))
        .collect();
    if let Err(e) = check_no_wrong_digest(&r.before, &images, &readers) {
        failed.push(format!("wrong digest: {e}"));
    }
    let unresolved = want.rows.iter().any(|x| x.contains(" unresolved"));
    if r.out.code != u8::from(unresolved) {
        failed.push(format!("exit code: want {}", u8::from(unresolved)));
    }
    let report = format!("{what} {mode}: {}\n{}", failed.join("\n"), r.report());
    (!failed.is_empty()).then_some(report)
}

/// The failures of a test's cells, reported together at its end (each
/// cell's planted violation is then seen in every shape it reaches).
#[derive(Default)]
pub struct Fails(Vec<String>);

impl Fails {
    pub fn cell(&mut self, what: &str, r: &Ran, mode: &str, want: &Expect) {
        self.0.extend(check_cell(what, r, mode, want));
    }

    pub fn eq<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, got: T, want: T, r: &Ran) {
        if got != want {
            let report = r.report();
            self.0
                .push(format!("{what}: got {got:?}, want {want:?}\n{report}"));
        }
    }

    /// The §G.3 lane control: pinned at its use sites in default mode,
    /// unchanged with `--no-variables`.
    pub fn ctl(&mut self, what: &str, r: &Ran, mode: &str) {
        let ctl = ctl_anyway();
        let want = match mode {
            "default" => ctl.pinned,
            _ => ctl.file.1.to_string(),
        };
        let got = r.after[ctl.file.0].clone();
        self.eq(&format!("{what} lane control"), got, want, r);
    }

    pub fn done(self) {
        assert!(self.0.is_empty(), "{}", self.0.join("\n\n"));
    }
}

/// E2: the comments `r` added or changed per file (`comments_added`),
/// files without a change left out.
pub fn comments(r: &Ran) -> BTreeMap<String, Vec<(usize, String)>> {
    let ctl = ctl_anyway().file.0;
    (r.before.iter())
        .filter(|(f, _)| *f != ctl)
        .map(|(f, b)| (f.clone(), comments_added(b, &r.after[f])))
        .filter(|(_, c)| !c.is_empty())
        .collect()
}

/// `(file, [(line, comment)])` pairs as a map.
pub fn comment_map(of: &[(&str, &[(usize, &str)])]) -> BTreeMap<String, Vec<(usize, String)>> {
    (of.iter())
        .map(|(f, c)| {
            let c = c.iter().map(|(l, t)| (*l, t.to_string())).collect();
            (f.to_string(), c)
        })
        .collect()
}

/// The files of `r` outside the lane control.
pub fn own(r: &Ran) -> BTreeMap<String, String> {
    let ctl = ctl_anyway().file.0;
    (r.after.iter())
        .filter(|(f, _)| *f != ctl)
        .map(|(f, t)| (f.clone(), t.clone()))
        .collect()
}
