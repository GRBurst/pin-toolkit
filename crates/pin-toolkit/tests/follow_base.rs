//! Keys-off goldens at BASE (V1e1a.T0b; D442, §F.9 of
//! `docs/plans/v1e1a-follow-api.md`): every corpus with an `include:` ×
//! mode (default, `--no-variables`) × format (human `-v`, `--json`), plus
//! `config show --origin` and `--help`, captured as exit code, stdout,
//! stderr and the stub request log, then frozen through [`base_view`].
//!
//! `base_view` is D442 as code: it maps the only output changes V1e-1a may
//! make with no new key back to BASE, structurally (the row-82 text, S40's
//! warning with the summary count it feeds, three `config show` lines, six
//! `--help` lines) and nothing else. The goldens and this file never change
//! after T0b (GOLD0).
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use std::path::Path;

use pin_core::oci::manifest_digest;
use pin_core::run::ResolverEnv;
use serde_json::{Value, json};
use support::{Scratch, group, run_group, write};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

// ---------------------------------------------------------------------------
// D442 as code
// ---------------------------------------------------------------------------

/// Row 82's tail (`include <label> is not read (…)`), V1e-1a's text for a
/// `project:`/`component:` include with no key set.
const ROW82_TAIL: &str = " is not read (no local copy; api-includes = false)";
/// BASE's D301 tail for every external include.
const D301_TAIL: &str = " is not followed in this version";
/// S40's warning after `include <label>` (VD51).
const S40_TAIL: &str =
    " is not followed in this version; variable uses of this pipeline are skipped";
/// BASE's labels of the includes V1e-1a never follows (`include.rs`:
/// `remote:<url>` for a `remote:` map and a bare URL, `template:<name>`).
/// §F.9 names `http://`/`https://`; BASE's remote label starts `remote:`.
const NOT_FOLLOWED: [&str; 2] = ["template:", "remote:"];
/// The `config show` keys V1e-1a adds (T2–T4).
const NEW_KEYS: [&str; 5] = [
    "plugins.gitlab-ci.follow",
    "plugins.gitlab-ci.api-includes",
    // V1e1b.T11 (D481).
    "plugins.gitlab-ci.api-sources",
    // V1e2b.T10 (D680).
    "plugins.gitlab-ci.check-upstream",
    "send-followed-text",
];
/// The `--help` flags V1e-1a adds (D455).
const NEW_FLAGS: [&str; 10] = [
    "--follow",
    "--no-follow",
    "--api-includes",
    "--no-api-includes",
    // V1e1b.T11 (D481).
    "--api-sources",
    "--no-api-sources",
    // V1e2b.T10 (D680).
    "--check-upstream",
    "--no-check-upstream",
    "--send-followed-text",
    "--no-send-followed-text",
];
const WARNING: &str = "pin-toolkit: warning: ";
const SUMMARY: &str = "pin-toolkit: summary: ";
const ORPHAN_NOTE: &str = "pin-toolkit: summary: note: ";

/// One captured run.
#[derive(Clone, Debug, PartialEq)]
struct Out {
    code: u8,
    stdout: Stdout,
    stderr: String,
    /// `METHOD path` of every stub request, sorted.
    requests: Vec<String>,
}

/// Human stdout as text, `--json` stdout as a value.
#[derive(Clone, Debug, PartialEq)]
enum Stdout {
    Text(String),
    Json(Value),
}

/// D442 as code (§F.9): `out` with the listed V1e-1a deltas mapped back to
/// BASE, every other byte as given. Exit code and request log pass as given.
fn base_view(out: &Out) -> Out {
    let (stderr, dropped) = drop_s40_lines(&row82_back(&drop_unread_notes(&out.stderr)));
    let stdout = match &out.stdout {
        Stdout::Text(t) => Stdout::Text(drop_new_lines(&row82_back(t))),
        Stdout::Json(v) => Stdout::Json(json_view(v)),
    };
    Out {
        code: out.code,
        stdout,
        stderr: fix_header(&stderr, dropped),
        requests: out.requests.clone(),
    }
}

/// A label V1e-1a gives row 82: one line, not a `remote:`/`template:` one.
fn row82_label(label: &str) -> bool {
    !label.is_empty() && !label.contains('\n') && !NOT_FOLLOWED.iter().any(|p| label.starts_with(p))
}

/// Rule 1: `include <L> is not read (no local copy; api-includes = false)`
/// → `include <L> is not followed in this version` for a row-82 label `<L>`
/// (the text from the last `include ` before the tail).
fn row82_back(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(ROW82_TAIL) {
        let head = &rest[..i];
        let label = head
            .rfind("include ")
            .map(|k| &head[k + "include ".len()..]);
        out.push_str(head);
        out.push_str(if label.is_some_and(row82_label) {
            D301_TAIL
        } else {
            ROW82_TAIL
        });
        rest = &rest[i + ROW82_TAIL.len()..];
    }
    out.push_str(rest);
    out
}

/// S40's message for a `remote:`/`template:` label.
fn is_s40(message: &str) -> bool {
    let label = message
        .strip_prefix("include ")
        .and_then(|m| m.strip_suffix(S40_TAIL));
    label.is_some_and(|l| !l.contains('\n') && NOT_FOLLOWED.iter().any(|p| l.starts_with(p)))
}

/// Rule 2 (human): drops every `pin-toolkit: warning: <S40 message>` line
/// (no file, no line); returns the text and how many were dropped.
fn drop_s40_lines(s: &str) -> (String, usize) {
    let mut dropped = 0;
    let kept = s
        .split_inclusive('\n')
        .filter(|l| {
            let body = l.strip_suffix('\n').unwrap_or(l);
            let s40 = body.strip_prefix(WARNING).is_some_and(is_s40);
            dropped += usize::from(s40);
            !s40
        })
        .collect();
    (kept, dropped)
}

/// Rule 5 (D563): drops every `pin-toolkit: note: include <L> is not read
/// (…)` line of a row-82 label `<L>`, the unread include's own note.
fn drop_unread_notes(s: &str) -> String {
    let note = |l: &str| {
        let body = l.strip_suffix('\n').unwrap_or(l);
        let label = body
            .strip_prefix("pin-toolkit: note: include ")
            .and_then(|m| m.strip_suffix(ROW82_TAIL));
        label.is_some_and(row82_label)
    };
    s.split_inclusive('\n').filter(|l| !note(l)).collect()
}

/// Rule 2 (summary): the header `<S> skipped, <U> unresolved, <W>
/// warning(s)` counts `dropped` fewer warnings; a block left with nothing
/// to report (no skip, no unresolved, no warning, no orphan note) loses its
/// header, as `summary_block` prints none. A header counting fewer than
/// `dropped` is a wrong count, never mapped (T30a L2, D544).
fn fix_header(s: &str, dropped: usize) -> String {
    if dropped == 0 {
        return s.to_string();
    }
    let orphans = s.lines().any(|l| l.starts_with(ORPHAN_NOTE));
    s.split_inclusive('\n')
        .filter_map(|l| {
            let Some((sk, un, w)) = header(l) else {
                return Some(l.to_string());
            };
            let w = w
                .checked_sub(dropped)
                .unwrap_or_else(|| panic!("header counts {w} warning(s), {dropped} dropped"));
            if sk + un + w == 0 && !orphans {
                return None;
            }
            let noun = if w == 1 { "warning" } else { "warnings" };
            Some(format!(
                "{SUMMARY}{sk} skipped, {un} unresolved, {w} {noun}\n"
            ))
        })
        .collect()
}

/// The counts of a summary header line.
fn header(l: &str) -> Option<(usize, usize, usize)> {
    let rest = l.strip_prefix(SUMMARY)?.strip_suffix('\n')?;
    let (sk, rest) = rest.split_once(" skipped, ")?;
    let (un, rest) = rest.split_once(" unresolved, ")?;
    let w = rest
        .strip_suffix(" warnings")
        .or_else(|| rest.strip_suffix(" warning"))?;
    Some((sk.parse().ok()?, un.parse().ok()?, w.parse().ok()?))
}

/// Rules 3 and 4: drops the `config show` lines of the new keys (also
/// commented out) and the `--help` lines of the new flags.
fn drop_new_lines(s: &str) -> String {
    let key = |l: &str| {
        let body = l.strip_prefix("# ").unwrap_or(l);
        NEW_KEYS
            .iter()
            .any(|k| body.strip_prefix(k).is_some_and(|r| r.starts_with(" = ")))
    };
    let flag = |l: &str| {
        let t = l.trim_start();
        l.starts_with("  ")
            && NEW_FLAGS.iter().any(|f| {
                t.strip_prefix(f)
                    .is_some_and(|r| r.is_empty() || r.starts_with(' '))
            })
    };
    s.split_inclusive('\n')
        .filter(|l| {
            let body = l.strip_suffix('\n').unwrap_or(l);
            !key(body) && !flag(body)
        })
        .collect()
}

/// Rules 1 and 2 over the JSON report as a value: every string through
/// rule 1; `warnings[]` loses S40's entries (class `follow`, no file, no
/// line). No JSON field counts warnings (T0, §A.5).
fn json_view(v: &Value) -> Value {
    let mut v = strings(v);
    if let Some(Value::Array(ws)) = v.get_mut("warnings") {
        ws.retain(|w| !s40_entry(w));
    }
    v
}

fn s40_entry(w: &Value) -> bool {
    let Some(m) = w.as_object() else {
        return false;
    };
    m.get("class") == Some(&json!("follow"))
        && !m.contains_key("file")
        && !m.contains_key("line")
        && m.get("message").and_then(Value::as_str).is_some_and(is_s40)
}

fn strings(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(row82_back(s)),
        Value::Array(xs) => Value::Array(xs.iter().map(strings).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), strings(x))).collect()),
        x => x.clone(),
    }
}

// ---------------------------------------------------------------------------
// Rendering (the golden text) and its inverse
// ---------------------------------------------------------------------------

/// The golden text: `exit:`, `stdout:` or `json:`, `stderr:` (each line
/// prefixed `| `, `|` when empty, `\ no newline` after a last line without
/// one), then `requests:` (`- METHOD path`).
fn render(o: &Out) -> String {
    let mut s = format!("exit: {}\n", o.code);
    match &o.stdout {
        Stdout::Text(t) => s += &format!("stdout:\n{}", block(t)),
        Stdout::Json(v) => {
            let pretty = serde_json::to_string_pretty(v).unwrap();
            s += &format!("json:\n{}", block(&format!("{pretty}\n")));
        }
    }
    s += &format!("stderr:\n{}requests:\n", block(&o.stderr));
    for r in &o.requests {
        s += &format!("- {r}\n");
    }
    s
}

fn block(t: &str) -> String {
    let mut s = String::new();
    for l in t.split_inclusive('\n') {
        let (body, nl) = l.strip_suffix('\n').map_or((l, false), |b| (b, true));
        s += if body.is_empty() { "|" } else { "| " };
        s += body;
        s.push('\n');
        if !nl {
            s += "\\ no newline\n";
        }
    }
    s
}

/// [`render`]'s inverse.
fn parse(text: &str) -> Out {
    let (mut code, mut section) = (0, "");
    let (mut stdout, mut json, mut stderr) = (String::new(), None::<String>, String::new());
    let mut requests = Vec::new();
    for l in text.lines() {
        let target = match section {
            "stdout" => Some(&mut stdout),
            "json" => Some(json.get_or_insert_with(String::new)),
            "stderr" => Some(&mut stderr),
            _ => None,
        };
        if let Some(c) = l.strip_prefix("exit: ") {
            code = c.parse().unwrap();
        } else if let Some(s) = l.strip_suffix(':').filter(|s| !s.contains(' ')) {
            section = match s {
                "stdout" | "json" | "stderr" | "requests" => s,
                _ => panic!("unknown section {l:?}"),
            };
            if section == "json" {
                json.get_or_insert_with(String::new);
            }
        } else if l == "\\ no newline" {
            target.unwrap().pop();
        } else if let Some(r) = l.strip_prefix("- ").filter(|_| section == "requests") {
            requests.push(r.to_string());
        } else {
            let body = l.strip_prefix("| ").or_else(|| (l == "|").then_some(""));
            let t = target.unwrap_or_else(|| panic!("line outside a block: {l:?}"));
            t.push_str(body.unwrap_or_else(|| panic!("not a block line: {l:?}")));
            t.push('\n');
        }
    }
    let stdout = match json {
        Some(j) => Stdout::Json(serde_json::from_str(&j).unwrap()),
        None => Stdout::Text(stdout),
    };
    Out {
        code,
        stdout,
        stderr,
        requests,
    }
}

// ---------------------------------------------------------------------------
// Corpora (§G.1) and the stub
// ---------------------------------------------------------------------------

const VERBOSE_CI: &str = include_str!("fixtures/verbose-notes/.gitlab-ci.yml");
const VERBOSE_REMOTE: &str = include_str!("fixtures/verbose-notes/remote.gitlab-ci.yml");
const VERBOSE_UNREAD: &str = include_str!("fixtures/verbose-notes/ci/unread.yml");
const DRIFT_VARIABLES: &str = include_str!("fixtures/drift/ci-variables.yml");
const DRIFT_COMPONENT: &str = include_str!("fixtures/drift/ci-variables-component.yml");
const VARIABLES_OFF: &str = "version = 1\n[pin]\nrules = [{ where = \"variable\", style = \"off\" }, { where = \"variable-part\", style = \"off\" }]\n";

/// S22 (and S24, the same files): a project include, the app defines `TAG`.
const S22: &str = "include:\n  - project: teama/ci-lib\n    file: build.yml\nvariables:\n  TAG: \"1.0\"\napp:\n  image: registry.example.com/teama/app:$TAG\n";
/// S39: an external include, no `$` target, no run-file definition.
const S39: &str = "include:\n  - project: teama/ci-lib\n    file: build.yml\napp:\n  image: registry.example.com/teama/app:1.0\n";
/// S40: a template include and a `$` target.
const S40: &str = "include:\n  - template: Security/SAST.gitlab-ci.yml\napp:\n  image: $REG/x\n";
/// S44: `GO_IMAGE` defined, the reader in the included file.
const S44: &str = "include:\n  - project: teama/ci-templates\n    file: go.yml\nvariables:\n  GO_IMAGE: registry.example.com/teamc/golang:1.26\n";
/// S28: the tag's variable comes from the included file.
const S28: &str = "include:\n  - project: teama/ci-lib\n    file: vars.yml\napp:\n  image: evil.example.com/x:$T-1\n";
/// A component include at `~latest`.
const COMPONENT_LATEST: &str = "include:\n  - component: gitlab.com/g/p/c@~latest\nvariables:\n  REG: registry.example.com/teama\napp:\n  image: $REG/app:1.0\n";
/// A `remote:` include.
const REMOTE: &str = "include:\n  - remote: https://example.com/ci/remote.yml\nvariables:\n  REG: registry.example.com/teama\napp:\n  image: $REG/app:1.0\n";

/// A corpus: its files (rel, text) and the project dirs given a `.git`
/// (none: the group folder is one loose project).
struct Corpus {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    repos: &'static [&'static str],
}

const CORPORA: &[Corpus] = &[
    Corpus {
        name: "verbose_notes",
        files: &[
            (".gitlab-ci.yml", VERBOSE_CI),
            ("remote.gitlab-ci.yml", VERBOSE_REMOTE),
            ("ci/unread.yml", VERBOSE_UNREAD),
        ],
        repos: &[],
    },
    Corpus {
        name: "drift",
        files: &[
            ("p3/.gitlab-ci.yml", DRIFT_VARIABLES),
            ("p4/.gitlab-ci.yml", DRIFT_VARIABLES),
            ("p4/.pin-toolkit.toml", VARIABLES_OFF),
            ("p5/.gitlab-ci.yml", DRIFT_COMPONENT),
        ],
        repos: &["p3", "p4", "p5"],
    },
    Corpus {
        name: "s22",
        files: &[(".gitlab-ci.yml", S22)],
        repos: &[],
    },
    Corpus {
        name: "s39",
        files: &[(".gitlab-ci.yml", S39)],
        repos: &[],
    },
    Corpus {
        name: "s40",
        files: &[(".gitlab-ci.yml", S40)],
        repos: &[],
    },
    Corpus {
        name: "s44",
        files: &[(".gitlab-ci.yml", S44)],
        repos: &[],
    },
    Corpus {
        name: "s28",
        files: &[(".gitlab-ci.yml", S28)],
        repos: &[],
    },
    Corpus {
        name: "component_latest",
        files: &[(".gitlab-ci.yml", COMPONENT_LATEST)],
        repos: &[],
    },
    Corpus {
        name: "remote",
        files: &[(".gitlab-ci.yml", REMOTE)],
        repos: &[],
    },
];

/// Every registry host a corpus names, mapped to the stub (any other host
/// would reach the network).
const HOSTS: [&str; 6] = [
    "docker.io",
    "ghcr.io",
    "registry.example.com",
    "reg.example.com",
    "evil.example.com",
    "example.com",
];

/// The stub: `/h/{host}/v2/{repo}/manifests/{tag}` answers a digest of
/// `{host}/{repo}:{tag}`; everything else (GitLab under `/gitlab`, Docker
/// Hub under `/hub`) is 404.
struct Stub;

impl Respond for Stub {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let found = req.url.path().strip_prefix("/h/").and_then(|rest| {
            let (host, rest) = rest.split_once("/v2/")?;
            let (repo, tag) = rest.split_once("/manifests/")?;
            Some(manifest_digest(format!("{host}/{repo}:{tag}").as_bytes()))
        });
        match found {
            Some(d) => ResponseTemplate::new(200).insert_header("docker-content-digest", d),
            None => ResponseTemplate::new(404),
        }
    }
}

fn tune(uri: String) -> impl FnOnce(&mut ResolverEnv) {
    move |env| {
        for host in HOSTS {
            let base = format!("{uri}/h/{host}");
            env.base_urls.registry.insert(host.to_string(), base);
        }
        env.base_urls.hub = Some(format!("{uri}/hub"));
        let gitlab = format!("{uri}/gitlab");
        env.base_urls
            .gitlab
            .insert("gitlab.com".to_string(), gitlab);
    }
}

/// Runs `argv` in a fresh copy of `files` (with `.git` in `repos`), HOME
/// and XDG dirs in a scratch folder; paths and the stub URI redacted.
async fn capture(name: &str, files: &[(&str, &str)], repos: &[&str], argv: &[&str]) -> Out {
    let root = Scratch(group(&format!("follow-base-{name}")));
    let home = Scratch(group(&format!("follow-base-home-{name}")));
    for (rel, text) in files {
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
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(Stub).mount(&server).await;
    let out = run_group(&root, argv, &vars, tune(server.uri())).await;
    let mut requests: Vec<String> = (server.received_requests().await.unwrap().iter())
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect();
    requests.sort();
    let redact = |s: &str| {
        s.replace(&server.uri(), "[STUB]")
            .replace(h, "[HOME]")
            .replace(root.to_str().unwrap(), "[ROOT]")
    };
    let stdout = if argv.contains(&"--json") {
        Stdout::Json(serde_json::from_str(&redact(&out.stdout)).unwrap())
    } else {
        Stdout::Text(redact(&out.stdout))
    };
    Out {
        code: out.code,
        stdout,
        stderr: redact(&out.stderr),
        requests,
    }
}

/// The S40 warnings (D467) [`base_view`] strips from `out`: stderr lines,
/// and JSON `warnings` entries (`None` for a human run).
fn s40_count(out: &Out) -> (usize, Option<usize>) {
    let json = match &out.stdout {
        Stdout::Json(v) => Some(
            (v.get("warnings").and_then(Value::as_array))
                .map_or(0, |ws| ws.iter().filter(|w| s40_entry(w)).count()),
        ),
        Stdout::Text(_) => None,
    };
    (drop_s40_lines(&out.stderr).1, json)
}

/// The S40 warnings each run of a corpus prints (D467; both modes): rule 2
/// maps what is there, never a delta that is absent (T29a, D544).
const S40_PRINTED: &[(&str, usize)] = &[("s40", 1), ("remote", 1)];

/// The goldens: every corpus × mode × format, `config show --origin` and
/// `--help`, each through [`base_view`] (D442); each run's S40 warnings
/// are [`S40_PRINTED`]'s count, so rule 2 is never vacuous.
#[tokio::test]
async fn follow_base_goldens() {
    for c in CORPORA {
        for (mode, flags) in [("default", &[][..]), ("no_variables", &["--no-variables"])] {
            for (format, f) in [("human", "-v"), ("json", "--json")] {
                let argv: Vec<&str> = ["pin-toolkit", f].iter().chain(flags).copied().collect();
                let name = format!("{}_{mode}_{format}", c.name);
                let out = capture(&name, c.files, c.repos, &argv).await;
                let s40 = (S40_PRINTED.iter().find(|(n, _)| *n == c.name)).map_or(0, |(_, k)| *k);
                let json = (format == "json").then_some(s40);
                assert_eq!(s40_count(&out), (s40, json), "{name}: S40 warnings");
                insta::assert_snapshot!(name, render(&base_view(&out)));
            }
        }
    }
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let out = capture("config_show", &[(".gitlab-ci.yml", S22)], &[], &show).await;
    insta::assert_snapshot!("config_show", render(&base_view(&out)));
    let out = capture("help", &[], &[], &["pin-toolkit", "--help"]).await;
    insta::assert_snapshot!("help", render(&base_view(&out)));
}

/// The frozen goldens (`tests/snapshots/follow_base__*.snap`), parsed.
fn goldens() -> Vec<(String, Out)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_str().unwrap().to_string();
        if !(name.starts_with("follow_base__") && name.ends_with(".snap")) {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap();
        let body = text.splitn(3, "---\n").nth(2).unwrap();
        assert_eq!(
            render(&parse(body)).trim_end(),
            body.trim_end(),
            "{name}: round trip"
        );
        out.push((name, parse(body)));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Guard: no BASE output holds a D442 form, so `base_view` is the
/// identity on every frozen golden (36 runs, `config show`, `--help`).
#[test]
fn base_view_identity_at_base() {
    let all = goldens();
    assert_eq!(all.len(), CORPORA.len() * 4 + 2);
    for (name, o) in all {
        assert_eq!(base_view(&o), o, "{name}");
    }
}

// ---------------------------------------------------------------------------
// Synthetic outputs (review H4)
// ---------------------------------------------------------------------------

fn human(stdout: &str, stderr: &str) -> Out {
    Out {
        code: 0,
        stdout: Stdout::Text(stdout.to_string()),
        stderr: stderr.to_string(),
        requests: vec!["GET /h/registry.example.com/v2/teama/app/manifests/1.0".into()],
    }
}

fn json_out(v: Value, stderr: &str) -> Out {
    Out {
        code: 1,
        stdout: Stdout::Json(v),
        stderr: stderr.to_string(),
        requests: vec![],
    }
}

const PROJECT: &str = "teama/ci-lib:build.yml";
const COMPONENT: &str = "gitlab.com/g/p/c@~latest";
const TEMPLATE: &str = "template:Security/SAST.gitlab-ci.yml";
const REMOTE_LABEL: &str = "remote:https://example.com/ci/remote.yml";

fn d301(label: &str) -> String {
    format!("include {label}{D301_TAIL}")
}

fn row82(label: &str) -> String {
    format!("include {label}{ROW82_TAIL}")
}

fn s40_line(label: &str) -> String {
    format!("{WARNING}include {label}{S40_TAIL}\n")
}

/// A BASE human output: a row and a `-v` note per label (`why` gives the
/// reason text of each), the summary block with `header` and `warnings`.
fn ba_human(why: &dyn Fn(&str) -> String, header: &str, warnings: &str) -> Out {
    let labels = [PROJECT, COMPONENT, TEMPLATE, REMOTE_LABEL];
    let rows: String = (labels.iter().enumerate())
        .map(|(i, l)| {
            format!(
                ".gitlab-ci.yml:{}  gitlab-ci:image  skipped ({})  $REG/app:1.0 -> -  # $REG/app:1.0\n",
                i + 1,
                why(l)
            )
        })
        .collect();
    let notes: String = (labels.iter().enumerate())
        .map(|(i, l)| {
            let at = i + 1;
            format!(
                "pin-toolkit: note: .gitlab-ci.yml:{at}: $REG not resolved ({})\n",
                why(l)
            )
        })
        .collect();
    let stdout = format!("{rows}pinned: 0, ok: 0, updated: 0, skipped: 4, unresolved: 0\n");
    let class = "pin-toolkit: summary: follow: 4 skipped (an include is not read): .gitlab-ci.yml:1, .gitlab-ci.yml:2, .gitlab-ci.yml:3, … +1 more\n";
    let stderr = format!("{notes}{SUMMARY}{header}\n{class}{warnings}");
    human(&stdout, &stderr)
}

/// BASE's reason, and V1e-1a's (row 82 for project and component labels).
fn ba_why(l: &str) -> String {
    d301(l)
}

fn new_why(l: &str) -> String {
    if NOT_FOLLOWED.iter().any(|p| l.starts_with(p)) {
        d301(l)
    } else {
        row82(l)
    }
}

const OTHER: &str = "pin-toolkit: warning: own registry path of . unknown (no origin remote); only trusted-registries count\n";

/// A BASE JSON report with one row per label and the warnings `ws`.
fn ba_json(why: &dyn Fn(&str) -> String, ws: Vec<Value>) -> Value {
    let rows: Vec<Value> = [PROJECT, COMPONENT, TEMPLATE, REMOTE_LABEL]
        .iter()
        .map(|l| json!({"file": ".gitlab-ci.yml", "status": "skipped", "reason": why(l), "reason_class": "follow"}))
        .collect();
    json!({"schema_version": 1, "results": rows, "summary": {"pinned": 0, "ok": 0, "updated": 0, "skipped": 4, "unresolved": 0}, "warnings": ws})
}

fn s40_entry_of(label: &str) -> Value {
    json!({"class": "follow", "message": format!("include {label}{S40_TAIL}")})
}

fn other_entry() -> Value {
    json!({"class": "trust", "message": "own registry path of . unknown (no origin remote)"})
}

const SHOW_BA: &str = "pin.style = \"digest\"  # default\nown-path-api = false  # default\nplugins.gitlab-ci.run = true  # default\nplugins.gitlab-ci.files = [\".gitlab-ci.yml\"]  # default\n";
const SHOW_NEW: &str = "pin.style = \"digest\"  # default\nown-path-api = false  # default\nsend-followed-text = false  # default\nplugins.gitlab-ci.run = true  # default\nplugins.gitlab-ci.follow = true  # default\nplugins.gitlab-ci.api-includes = false  # default\nplugins.gitlab-ci.api-sources = false  # default\nplugins.gitlab-ci.check-upstream = false  # default\nplugins.gitlab-ci.files = [\".gitlab-ci.yml\"]  # default\n";
const HELP_BA: &str = "Options:\n      --own-path-api              Ask the GitLab projects API\n      --no-own-path-api           Turn off --own-path-api\n  -h, --help                      Print help\n";
const HELP_NEW: &str = "Options:\n      --own-path-api              Ask the GitLab projects API\n      --no-own-path-api           Turn off --own-path-api\n      --follow                    Follow includes\n      --no-follow                 Turn off --follow\n      --api-includes              Read included files\n      --no-api-includes           Turn off --api-includes\n      --api-sources               Read sources URL entries\n      --no-api-sources            Turn off --api-sources\n      --check-upstream            Ask GitLab first\n      --no-check-upstream         Turn off --check-upstream\n      --send-followed-text        Send followed text\n      --no-send-followed-text     Turn off --send-followed-text\n  -h, --help                      Print help\n";

/// Post-change outputs (human and JSON; one and two S40 warnings; singular
/// and plural headers; a block BASE did not print) map to the BASE output
/// they were derived from; a `template:` label with the row-82 tail is not
/// mapped.
#[test]
fn base_view_maps_d442_forms() {
    let h = |n: usize| {
        let noun = if n == 1 { "warning" } else { "warnings" };
        format!("4 skipped, 0 unresolved, {n} {noun}")
    };
    let cases = [
        // one S40 warning: 0 → 1 (plural → singular)
        (
            ba_human(&ba_why, &h(0), ""),
            ba_human(&new_why, &h(1), &s40_line(TEMPLATE)),
        ),
        // one S40 warning beside another: 1 → 2 (singular → plural)
        (
            ba_human(&ba_why, &h(1), OTHER),
            ba_human(&new_why, &h(2), &format!("{OTHER}{}", s40_line(TEMPLATE))),
        ),
        // two S40 warnings: 1 → 3
        (
            ba_human(&ba_why, &h(1), OTHER),
            ba_human(
                &new_why,
                &h(3),
                &format!("{}{OTHER}{}", s40_line(REMOTE_LABEL), s40_line(TEMPLATE)),
            ),
        ),
        (
            json_out(ba_json(&ba_why, vec![other_entry()]), OTHER),
            json_out(
                ba_json(&new_why, vec![s40_entry_of(TEMPLATE), other_entry()]),
                OTHER,
            ),
        ),
        (
            json_out(ba_json(&ba_why, vec![]), ""),
            json_out(
                ba_json(
                    &new_why,
                    vec![s40_entry_of(REMOTE_LABEL), s40_entry_of(TEMPLATE)],
                ),
                "",
            ),
        ),
        (human(SHOW_BA, ""), human(SHOW_NEW, "")),
        (human(HELP_BA, ""), human(HELP_NEW, "")),
    ];
    for (i, (ba, new)) in cases.iter().enumerate() {
        assert_ne!(ba, new, "case {i} is a delta");
        assert_eq!(&base_view(new), ba, "case {i}");
    }
    // BASE printed no block: the warning's header goes with the warning.
    let ba = human("pinned: 1\n", "pin-toolkit: note: n\n");
    let new = human(
        "pinned: 1\n",
        &format!(
            "pin-toolkit: note: n\n{SUMMARY}0 skipped, 0 unresolved, 1 warning\n{}",
            s40_line(TEMPLATE)
        ),
    );
    assert_eq!(base_view(&new), ba);
    // Never row 82 for `template:`: such a line is a regression, not a delta.
    let wrong = human(&format!("skipped ({})\n", row82(TEMPLATE)), "");
    assert_eq!(base_view(&wrong), wrong);
}

/// A header counting fewer warnings than the S40 lines dropped is a wrong
/// count: `base_view` panics instead of hiding it (T30a L2, D544).
#[test]
#[should_panic(expected = "header counts 0 warning(s), 1 dropped")]
fn base_view_header_underflow_panics() {
    let h = "4 skipped, 0 unresolved, 0 warnings";
    base_view(&ba_human(&new_why, h, &s40_line(TEMPLATE)));
}

/// Exactness: BASE plus each listed delta alone maps to BASE; near misses
/// (an S40 tail on a project label, another warning, another `config show`
/// key or flag, a row-82 tail on a `remote:` label, an S40 entry of another
/// class or with a file) survive byte for byte.
#[test]
fn base_view_removes_only_listed() {
    let header = "4 skipped, 0 unresolved, 1 warning";
    let ba = ba_human(&ba_why, header, OTHER);
    let with = |stdout: &str, stderr: &str| {
        let (Stdout::Text(s), e) = (&ba.stdout, &ba.stderr) else {
            unreachable!()
        };
        human(&format!("{s}{stdout}"), &format!("{e}{stderr}"))
    };
    let two = "4 skipped, 0 unresolved, 2 warnings";
    let deltas = [
        ba_human(
            &|l| if l == PROJECT { row82(l) } else { d301(l) },
            header,
            OTHER,
        ),
        ba_human(
            &|l| if l == COMPONENT { row82(l) } else { d301(l) },
            header,
            OTHER,
        ),
        ba_human(&ba_why, two, &format!("{OTHER}{}", s40_line(TEMPLATE))),
        ba_human(&ba_why, two, &format!("{OTHER}{}", s40_line(REMOTE_LABEL))),
        with("plugins.gitlab-ci.follow = true  # default\n", ""),
        with("plugins.gitlab-ci.api-includes = false  # default\n", ""),
        with("# send-followed-text = false\n", ""),
        with("      --no-follow                 Turn off --follow\n", ""),
        with("      --send-followed-text\n", ""),
    ];
    for (i, d) in deltas.iter().enumerate() {
        assert_ne!(d, &ba, "delta {i}");
        assert_eq!(base_view(d), ba, "delta {i}");
    }
    let near = [
        ba_human(&ba_why, two, &format!("{OTHER}{}", s40_line(PROJECT))),
        ba_human(
            &ba_why,
            two,
            &format!("{OTHER}{WARNING}include {TEMPLATE} could not be read (HTTP 404)\n"),
        ),
        ba_human(
            &ba_why,
            two,
            &format!("{OTHER}{WARNING}.gitlab-ci.yml:1: include {TEMPLATE}{S40_TAIL}\n"),
        ),
        ba_human(
            &|l| if l == REMOTE_LABEL { row82(l) } else { d301(l) },
            header,
            OTHER,
        ),
        with("plugins.gitlab-ci.follow-ups = true  # default\n", ""),
        with("own-path-api = false  # default\n", ""),
        with("send-followed-text-x = 1\n", ""),
        with("      --follow-up                 Follow up\n", ""),
        with("--follow at the start of a line\n", ""),
        json_out(
            ba_json(
                &ba_why,
                vec![json!({"class": "trust", "message": format!("include {TEMPLATE}{S40_TAIL}")})],
            ),
            "",
        ),
        json_out(
            ba_json(
                &ba_why,
                vec![
                    json!({"class": "follow", "file": ".gitlab-ci.yml", "message": format!("include {TEMPLATE}{S40_TAIL}")}),
                ],
            ),
            "",
        ),
        json_out(ba_json(&ba_why, vec![s40_entry_of(PROJECT)]), ""),
    ];
    for (i, n) in near.iter().enumerate() {
        assert_eq!(&base_view(n), n, "near miss {i}");
    }
    // Row 82 on every label: only the project and component texts map.
    let all = json_out(ba_json(&row82, vec![]), "");
    let kept = |l: &str| {
        if NOT_FOLLOWED.iter().any(|p| l.starts_with(p)) {
            row82(l)
        } else {
            d301(l)
        }
    };
    assert_eq!(base_view(&all), json_out(ba_json(&kept, vec![]), ""));
}
