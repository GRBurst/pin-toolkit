//! `--debug` / `PIN_TOOLKIT_DEBUG` end to end (M5a, design §5): debug
//! lines go to stderr only, first and prefixed, and never carry a secret.
#![cfg(feature = "gitlab-ci")]

#[path = "../../pin-gitlab-ci/tests/common/mod.rs"]
mod common;
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Fakes, start_fakes};
use pin_toolkit::{Output, Process, main_with};
use support::{args, fakes, no_summary, repo, run_tuned, write};

const PREFIX: &str = "pin-toolkit: debug: ";
const DEBUG: &str = "PIN_TOOLKIT_DEBUG";

/// A scratch repo with one image reference.
fn one_image(name: &str) -> PathBuf {
    let root = repo(name);
    write(&root, ".gitlab-ci.yml", "job:\n  image: alpine:3.20\n");
    root
}

/// A reference whose registry refuses the connection at once (no fakes,
/// no network): one `http HEAD … -> error: …` line.
const REFUSED: &str = "job:\n  image: 127.0.0.1:1/x:1\n";
const REFUSED_LINE: &str =
    "pin-toolkit: debug: http HEAD https://127.0.0.1:1/v2/x/manifests/1 -> error: ";

/// `pin-toolkit --dry-run {extra}` in `root` against the fakes.
async fn dry(f: &Fakes, root: &Path, extra: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut argv = vec!["pin-toolkit", "--dry-run"];
    argv.extend(extra);
    run_tuned(root, &argv, vars, fakes(f.registry.uri(), f.gitlab.uri())).await
}

#[tokio::test]
async fn debug_off_by_default() {
    let f = start_fakes().await;
    let root = one_image("debug-off");
    for vars in [&[][..], &[(DEBUG, "0")], &[(DEBUG, "")]] {
        let out = dry(&f, &root, &[], vars).await;
        assert_eq!(out.code, 0, "{vars:?}: {}", out.stderr);
        assert!(!out.stderr.contains("debug:"), "{vars:?}: {}", out.stderr);
    }
}

#[tokio::test]
async fn debug_flag_prints_http_lines() {
    let f = start_fakes().await;
    let root = one_image("debug-flag");
    let out = dry(&f, &root, &["--debug"], &[("PIN_TOOLKIT_FOO", "1")]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr.contains(&format!("{PREFIX}http HEAD ")),
        "{}",
        out.stderr
    );
    // Collected lines come first, before the other stderr lines.
    assert!(out.stderr.starts_with(PREFIX), "{}", out.stderr);
    assert!(
        out.stderr.ends_with(
            "pin-toolkit: warning: ignoring unknown environment variable PIN_TOOLKIT_FOO\n"
        ),
        "{}",
        out.stderr
    );
    // --debug also shows notes (PD26); M-O.T22 (D233, J1 R-ORDER): the
    // project note is the second last line, before the warning.
    let stderr = no_summary(&out.stderr);
    let mut lines = stderr.lines();
    lines.next_back();
    let note = lines.next_back();
    assert_eq!(
        note,
        Some("pin-toolkit: note: project .: group none; repo none"),
        "{}",
        out.stderr
    );
    assert!(lines.all(|l| l.starts_with(PREFIX)), "{}", out.stderr);
}

#[tokio::test]
async fn debug_env_equals_flag() {
    let f = start_fakes().await;
    let root = one_image("debug-env");
    let flag = dry(&f, &root, &["--debug"], &[]).await;
    assert!(flag.stderr.contains("http HEAD "), "{}", flag.stderr);
    for v in ["1", "true"] {
        let env = dry(&f, &root, &[], &[(DEBUG, v)]).await;
        assert_eq!(env, flag, "{DEBUG}={v}");
    }
}

#[tokio::test]
async fn debug_bad_env_exit_2() {
    let f = start_fakes().await;
    let root = one_image("debug-bad-env");
    let out = dry(&f, &root, &[], &[(DEBUG, "maybe")]).await;
    assert_eq!(
        out,
        Output {
            stdout: String::new(),
            stderr: format!("pin-toolkit: {DEBUG}: expected true, false, 1 or 0\n"),
            code: 2,
        }
    );
}

#[tokio::test]
async fn stdout_identical_with_debug() {
    let f = start_fakes().await;
    let root = one_image("debug-stdout");
    for extra in [&[][..], &["--json"]] {
        let plain = dry(&f, &root, extra, &[]).await;
        let mut argv = extra.to_vec();
        argv.push("--debug");
        let debug = dry(&f, &root, &argv, &[]).await;
        assert!(!plain.stdout.is_empty(), "{extra:?}");
        assert_eq!(debug.stdout, plain.stdout, "{extra:?}");
        assert_eq!(debug.code, plain.code, "{extra:?}");
    }
    // Not a configuration field: `config show` is unchanged.
    let show = ["pin-toolkit", "config", "show", "--origin"];
    let plain = run_tuned(&root, &show, &[], |_| {}).await;
    let debug = run_tuned(
        &root,
        &[&show[..], &["--debug"]].concat(),
        &[(DEBUG, "1")],
        |_| {},
    )
    .await;
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert_eq!(debug, plain);
}

/// The binary streams the lines (`DebugOut::Live`): each reaches its
/// stderr exactly once, none reaches stdout.
#[test]
fn binary_streams_debug_to_stderr() {
    let root = repo("debug-binary");
    write(&root, ".gitlab-ci.yml", REFUSED);
    let out = Command::new(env!("CARGO_BIN_EXE_pin-toolkit"))
        .args(["--dry-run", "--debug"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(stdout.contains("unresolved"), "{stdout}");
    assert!(!stdout.contains("debug:"), "{stdout}");
    assert_eq!(stderr.matches(REFUSED_LINE).count(), 1, "{stderr}");
}

/// `main_with` writes the lines itself, as they occur: its `Output` holds
/// none of them.
#[test]
fn main_with_writes_lines_live() {
    let root = repo("debug-main-with");
    write(&root, ".gitlab-ci.yml", REFUSED);
    let out = main_with(Process {
        args: args(&["pin-toolkit", "--dry-run", "--debug"]),
        env: Default::default(),
        cwd: root,
        git_ceiling: None,
        owner_check: None,
        terminal: None,
        store_dir: None,
    });
    assert!(out.stdout.contains("unresolved"), "{}", out.stdout);
    assert!(!out.stderr.contains("debug:"), "{}", out.stderr);
}

// ---- M5a.T2: no secret reaches the output (design §5) ----

#[cfg(unix)]
mod leaks {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, SystemTime};

    use pin_core::net::FakeClock;
    use pin_toolkit::Output;
    use serde_json::json;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    use super::support::{repo, run_tuned, write};

    /// The registry token the fake issues (a secret as well).
    const TOKEN: &str = "tok-SECRET-VALUE-T";
    const ACR_REFRESH: &str = "SECRET-VALUE-ACR";
    const GL_TOKEN: &str = "glpat-SECRET-VALUE-GL";
    const JOB_TOKEN: &str = "job-SECRET-VALUE-CJ";
    const BOUND_TOKEN: &str = "bound-SECRET-VALUE-B";
    /// `(user, secret)` pairs sent as Basic credentials.
    const BASIC: [(&str, &str); 4] = [
        ("hubuser", "hub-SECRET-VALUE-D"),
        ("u", "auth-SECRET-VALUE-9"),
        ("pu", "pw-SECRET-VALUE-P"),
        ("su", "store-SECRET-VALUE-S"),
    ];
    const GH_TOKEN: &str = "ghp-SECRET-VALUE-G";
    /// A query value in the token realm the fake names (review M5 L2): the
    /// `http GET {realm}?…` and `www-authenticate` lines must print it as
    /// `REDACTED`, so `redact_url`/`redact_www` are pinned end to end.
    const REALM_SECRET: &str = "SECRET-VALUE-R";

    /// Standard base64 with padding (no dependency for one test).
    fn b64(s: &str) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for c in s.as_bytes().chunks(3) {
            let n = c
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
            for i in 0..4 {
                out.push(if i <= c.len() {
                    A[(n >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        out
    }

    fn basic(user: &str, secret: &str) -> String {
        format!("Basic {}", b64(&format!("{user}:{secret}")))
    }

    /// What the token endpoint and GitLab answer (review M5 L3: the
    /// failure paths run with every secret in play too).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Mode {
        /// The token for the expected credentials; GitLab answers.
        Ok,
        /// 401 to every token request (GET and refresh POST) and to GitLab.
        Deny,
        /// 200 with a body that is not JSON but holds a secret, on the
        /// token endpoint and GitLab; the store helper answers broken JSON
        /// around its Secret.
        Garbage,
    }

    /// Fake registry for every mapped host (repos tell them apart): a
    /// manifest request without the issued token gets a Bearer challenge;
    /// `/token` issues [`TOKEN`] only for the expected credentials of the
    /// scope's repository (GET), or the az refresh form (POST), in
    /// [`Mode::Ok`]; the first authorised `library/alpine` request gets
    /// `429 Retry-After: 1`. `presented` records each repository whose
    /// expected credentials reached `/token`.
    struct Registry {
        uri: String,
        limited: AtomicBool,
        mode: Mode,
        presented: Arc<Mutex<BTreeSet<String>>>,
    }

    impl Registry {
        fn expected(repo: &str) -> Option<String> {
            Some(match repo {
                "library/alpine" => basic(BASIC[0].0, BASIC[0].1),
                "o/gh" => format!("Bearer {GH_TOKEN}"),
                "o/a" => basic(BASIC[1].0, BASIC[1].1),
                "o/p" => basic(BASIC[2].0, BASIC[2].1),
                "o/s" => basic(BASIC[3].0, BASIC[3].1),
                _ => return None,
            })
        }

        fn token(&self, req: &Request, auth: &str) -> ResponseTemplate {
            let form = match req.method.as_str() {
                "POST" => req
                    .url
                    .join(&format!("?{}", String::from_utf8_lossy(&req.body)))
                    .unwrap(),
                _ => req.url.clone(),
            };
            let q: BTreeMap<String, String> = form.query_pairs().into_owned().collect();
            let repo = q
                .get("scope")
                .and_then(|s| s.strip_prefix("repository:"))
                .and_then(|s| s.strip_suffix(":pull"))
                .unwrap_or_default();
            let post = req.method.as_str() == "POST";
            let presented = if post {
                repo == "o/z"
                    && q.get("grant_type").map(String::as_str) == Some("refresh_token")
                    && q.get("refresh_token").map(String::as_str) == Some(ACR_REFRESH)
            } else {
                Self::expected(repo).as_deref() == Some(auth)
            };
            if presented {
                self.presented.lock().unwrap().insert(repo.to_string());
            }
            match (self.mode, presented) {
                (Mode::Ok, true) if post => {
                    ResponseTemplate::new(200).set_body_json(json!({ "access_token": TOKEN }))
                }
                (Mode::Ok, true) => {
                    ResponseTemplate::new(200).set_body_json(json!({ "token": TOKEN }))
                }
                (Mode::Garbage, _) => {
                    ResponseTemplate::new(200).set_body_string(format!("{{\"token\": \"{TOKEN}\""))
                }
                _ => ResponseTemplate::new(401),
            }
        }
    }

    impl Respond for Registry {
        fn respond(&self, req: &Request) -> ResponseTemplate {
            let auth = req
                .headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            if req.url.path() == "/token" {
                return self.token(req, auth);
            }
            let Some((repo, _)) = req
                .url
                .path()
                .strip_prefix("/v2/")
                .and_then(|r| r.split_once("/manifests/"))
            else {
                return ResponseTemplate::new(404);
            };
            if auth != format!("Bearer {TOKEN}") {
                return ResponseTemplate::new(401).insert_header(
                    "www-authenticate",
                    format!(
                        r#"Bearer realm="{}/token?token={REALM_SECRET}",service="reg",scope="repository:{repo}:pull""#,
                        self.uri
                    ),
                );
            }
            if repo == "library/alpine" && !self.limited.swap(true, Ordering::SeqCst) {
                return ResponseTemplate::new(429).insert_header("retry-after", "1");
            }
            ResponseTemplate::new(200).insert_header(
                "docker-content-digest",
                format!("sha256:{}", "ab".repeat(32)),
            )
        }
    }

    async fn registry() -> MockServer {
        registry_with(Mode::Ok, Arc::default()).await
    }

    async fn registry_with(mode: Mode, presented: Arc<Mutex<BTreeSet<String>>>) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(wiremock::matchers::any())
            .respond_with(Registry {
                uri: server.uri(),
                limited: AtomicBool::new(false),
                mode,
                presented,
            })
            .mount(&server)
            .await;
        server
    }

    /// An executable `#!/bin/sh` script `dir/name`.
    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// A home with `docker/config.json` = `config` (for `DOCKER_CONFIG`).
    fn home(name: &str, config: serde_json::Value) -> PathBuf {
        let home = repo(name);
        write(&home, "docker/config.json", &config.to_string());
        home
    }

    /// No marker, raw or as base64, in stdout or stderr.
    fn assert_no_secret(out: &Output) {
        let mut planted: Vec<String> = BASIC
            .iter()
            .map(|(u, s)| b64(&format!("{u}:{s}")))
            .collect();
        for s in [
            TOKEN,
            ACR_REFRESH,
            GL_TOKEN,
            JOB_TOKEN,
            BOUND_TOKEN,
            GH_TOKEN,
        ] {
            planted.push(b64(s));
        }
        for (name, text) in [("stdout", &out.stdout), ("stderr", &out.stderr)] {
            assert!(!text.contains("SECRET-VALUE"), "{name}: {text}");
            assert!(!text.contains("HELPER-STDERR-MARK"), "{name}: {text}");
            for p in &planted {
                let p = p.trim_end_matches('=');
                assert!(!text.contains(p), "{name} has base64 {p}: {text}");
            }
        }
    }

    const IMAGES: &str = "a:\n  image: alpine:3.20\n\
        b:\n  image: ghcr.io/o/gh:1\n\
        c:\n  image: auth.example.com/o/a:1\n\
        d:\n  image: pw.example.com/o/p:1\n\
        e:\n  image: x.azurecr.io/o/z:1\n\
        f:\n  image: store.example.com/o/s:1\n";
    const REGISTRY_HOSTS: [&str; 6] = [
        "docker.io",
        "ghcr.io",
        "auth.example.com",
        "pw.example.com",
        "x.azurecr.io",
        "store.example.com",
    ];
    const GITLAB_HOSTS: [&str; 3] = ["gitlab.com", "ci.example.com", "bound.example.com"];

    /// The branch (or branch list) answer in `mode`.
    fn ok(mode: Mode, list: bool) -> ResponseTemplate {
        let commit = json!({"id": "e3262fdd0914fa823210cdb79a8c421e2cef79d8"});
        match mode {
            Mode::Ok => ResponseTemplate::new(200).set_body_json(if list {
                json!([{"name": "main", "commit": commit}])
            } else {
                json!({ "commit": commit })
            }),
            Mode::Deny => ResponseTemplate::new(401),
            Mode::Garbage => ResponseTemplate::new(200)
                .set_body_string("{\"commit\": {\"id\": \"SECRET-VALUE-GJ\""),
        }
    }

    /// Branch `main` of `g/pa` (GITLAB_TOKEN), `g/pb` (CI_JOB_TOKEN, list
    /// endpoint) and `g/pc` (bound token) answers only with its token.
    async fn gitlab(mode: Mode) -> MockServer {
        let gl = MockServer::start().await;
        for (project, name, value) in [
            ("g%2Fpa", "PRIVATE-TOKEN", GL_TOKEN),
            ("g%2Fpc", "PRIVATE-TOKEN", BOUND_TOKEN),
        ] {
            Mock::given(method("GET"))
                .and(path(format!(
                    "/projects/{project}/repository/branches/main"
                )))
                .and(header(name, value))
                .respond_with(ok(mode, false))
                .expect(1..)
                .mount(&gl)
                .await;
        }
        Mock::given(method("GET"))
            .and(path("/projects/g%2Fpb/repository/branches"))
            .and(query_param("search", "main"))
            .and(header("JOB-TOKEN", JOB_TOKEN))
            .respond_with(ok(mode, true))
            .expect(1..)
            .mount(&gl)
            .await;
        gl
    }

    /// One `--debug --dry-run` over 9 references, each served by another
    /// credential source holding a `SECRET-VALUE` marker, against fakes in
    /// `mode`.
    struct LeakRun {
        out: Output,
        gl: MockServer,
        clock: Arc<FakeClock>,
        presented: Arc<Mutex<BTreeSet<String>>>,
    }

    async fn leak_run(tag: &str, mode: Mode) -> LeakRun {
        let presented = Arc::default();
        let (reg, gl) = (
            registry_with(mode, Arc::clone(&presented)).await,
            gitlab(mode).await,
        );
        let root = repo(tag);
        write(
            &root,
            ".pin-toolkit.toml",
            "version = 1\n[plugins.gitlab-ci]\n\
             gitlab-hosts = [\"ci.example.com\", \"bound.example.com\"]\n",
        );
        // `component` is a root key: one per file (gitlab-ci default globs).
        write(
            &root,
            ".gitlab-ci.yml",
            &format!("component: gitlab.com/g/pa/c@main\n{IMAGES}"),
        );
        write(
            &root,
            ".gitlab/ci/b.yml",
            "component: ci.example.com/g/pb/c@main\n",
        );
        write(
            &root,
            ".gitlab/ci/c.yml",
            "component: bound.example.com/g/pc/c@main\n",
        );
        let home = home(
            &format!("{tag}-home"),
            json!({
                "credsStore": "pintest",
                "auths": {
                    "auth.example.com": {"auth": b64(&format!("{}:{}", BASIC[1].0, BASIC[1].1))},
                    "pw.example.com": {"username": BASIC[2].0, "password": BASIC[2].1},
                    "x.azurecr.io": {
                        "auth": b64("00000000-0000-0000-0000-000000000000:"),
                        "identitytoken": ACR_REFRESH
                    }
                }
            }),
        );
        script(
            &home.join("bin"),
            "docker-credential-pintest",
            &format!(
                "read -r server\n\
                 if [ \"$server\" = store.example.com ]; then\n  \
                 printf '%s' '{{\"Username\":\"{}\",\"Secret\":\"{}\"{}'\n  exit 0\nfi\n\
                 echo 'no entry SECRET-VALUE-HM'\necho HELPER-STDERR-MARK >&2\nexit 1",
                BASIC[3].0,
                BASIC[3].1,
                if mode == Mode::Garbage { "" } else { "}" }
            ),
        );
        write(
            &home,
            "xdg/pin-toolkit/config.toml",
            "version = 1\n[hosts.\"bound.example.com\"]\nkind = \"gitlab\"\ntoken-env = \"BOUND_TOK\"\n",
        );
        let (h, bin, docker, xdg) = (
            home.display().to_string(),
            home.join("bin").display().to_string(),
            home.join("docker").display().to_string(),
            home.join("xdg").display().to_string(),
        );
        let vars = [
            ("HOME", h.as_str()),
            ("PATH", bin.as_str()),
            ("DOCKER_CONFIG", docker.as_str()),
            ("XDG_CONFIG_HOME", xdg.as_str()),
            ("DOCKERHUB_USER", BASIC[0].0),
            ("DOCKERHUB_TOKEN", BASIC[0].1),
            ("GITHUB_TOKEN", GH_TOKEN),
            ("GITLAB_TOKEN", GL_TOKEN),
            ("CI_JOB_TOKEN", JOB_TOKEN),
            ("CI_SERVER_HOST", "ci.example.com"),
            ("BOUND_TOK", BOUND_TOKEN),
        ];
        let clock = FakeClock::new(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000));
        let (r, g, c) = (reg.uri(), gl.uri(), clock.clone());
        let tune = move |env: &mut pin_core::run::ResolverEnv| {
            for host in REGISTRY_HOSTS {
                env.base_urls.registry.insert(host.to_string(), r.clone());
            }
            for host in GITLAB_HOSTS {
                env.base_urls.gitlab.insert(host.to_string(), g.clone());
            }
            env.net.clock = c;
        };
        let argv = [
            "pin-toolkit",
            "--debug",
            "--dry-run",
            "--gitlab-host",
            "gitlab.com",
        ];
        let out = run_tuned(&root, &argv, &vars, tune).await;
        LeakRun {
            out,
            gl,
            clock,
            presented,
        }
    }

    /// The repositories whose expected credentials reach `/token`: every
    /// registry source.
    const REPOS: [&str; 6] = ["library/alpine", "o/a", "o/gh", "o/p", "o/s", "o/z"];

    /// Design §5 / M5a.T2: every credential source holds a `SECRET-VALUE`
    /// marker (T1 env, config `auth`, `password`, the az acr login entry's
    /// identitytoken and its refresh POST, a credsStore helper Secret, the
    /// token body, the GitLab tokens); a 401 -> token -> 429 -> 200 flow.
    /// Every source is used (all 9 rows pinned), none leaks.
    #[tokio::test]
    async fn debug_leaks_no_secret() {
        let LeakRun {
            out,
            gl,
            clock,
            presented,
        } = leak_run("debug-leak", Mode::Ok).await;
        assert_eq!(
            *presented.lock().unwrap(),
            BTreeSet::from(REPOS.map(String::from))
        );
        assert_eq!(
            out.code, 0,
            "stdout: {}\nstderr: {}",
            out.stdout, out.stderr
        );
        assert!(
            out.stdout
                .ends_with("pinned: 9, ok: 0, updated: 0, skipped: 0, unresolved: 0\n"),
            "{}",
            out.stdout
        );
        assert_no_secret(&out);
        for want in [
            "pin-toolkit: debug: http HEAD ",
            "pin-toolkit: debug: http POST ",
            "pin-toolkit: debug: retry ",
            "pin-toolkit: debug: creds x.azurecr.io/o/z: ",
            "pin-toolkit: debug: creds store.example.com/o/s: ",
            "pin-toolkit: debug: helper docker-credential-pintest for auth.example.com: exit status 1",
            "pin-toolkit: debug: creds gitlab gitlab.com: GITLAB_TOKEN (PRIVATE-TOKEN)",
            "pin-toolkit: debug: creds gitlab ci.example.com: CI_JOB_TOKEN (JOB-TOKEN)",
            "pin-toolkit: debug: creds gitlab bound.example.com: [hosts] token-env binding (PRIVATE-TOKEN)",
            "/token?token=REDACTED&service=reg&scope=",
            "/token?token=REDACTED\",service=\"reg\"",
        ] {
            assert!(out.stderr.contains(want), "{want}: {}", out.stderr);
        }
        assert_eq!(clock.slept(), [Duration::from_secs(1)]);
        gl.verify().await;
    }

    /// Review M5 L3: the failure paths with every secret in play. The
    /// token endpoint and GitLab deny every credential (401), or answer a
    /// body that is not JSON but holds a secret (the store helper too):
    /// every row is unresolved with a fixed reason, and nothing leaks.
    #[tokio::test]
    async fn failure_paths_leak_no_secret() {
        for (mode, reason) in [
            (Mode::Deny, "token denied"),
            (Mode::Garbage, "token response is not JSON"),
        ] {
            let tag = format!("debug-leak-{mode:?}").to_lowercase();
            let LeakRun {
                out, gl, presented, ..
            } = leak_run(&tag, mode).await;
            assert_eq!(out.code, 1, "{mode:?}: {}\n{}", out.stdout, out.stderr);
            assert!(
                out.stdout
                    .ends_with("pinned: 0, ok: 0, updated: 0, skipped: 0, unresolved: 9\n"),
                "{mode:?}: {}",
                out.stdout
            );
            assert!(out.stdout.contains(reason), "{mode:?}: {}", out.stdout);
            assert_no_secret(&out);
            // Each credential reached its endpoint (the helper's broken
            // answer is no credential, so `o/s` asks anonymously).
            let want: BTreeSet<String> = REPOS
                .iter()
                .filter(|r| mode == Mode::Deny || **r != "o/s")
                .map(|r| r.to_string())
                .collect();
            assert_eq!(*presented.lock().unwrap(), want, "{mode:?}");
            if mode == Mode::Garbage {
                let line = "pin-toolkit: debug: helper docker-credential-pintest for store.example.com: output is not credentials JSON\n";
                assert!(out.stderr.contains(line), "{}", out.stderr);
            }
            gl.verify().await;
        }
    }

    /// A config whose `credsStore` is `name`, no `auths`.
    fn store_only(tag: &str, name: &str) -> PathBuf {
        home(tag, json!({ "credsStore": name }))
    }

    /// Helper stdout and stderr never appear, with or without `--debug`;
    /// the debug line names the helper and the fixed reason only.
    #[tokio::test]
    async fn helper_output_never_reaches_output() {
        let reg = registry().await;
        let root = repo("debug-helper-out");
        write(
            &root,
            ".gitlab-ci.yml",
            "f:\n  image: store.example.com/o/s:1\n",
        );
        let home = store_only("debug-helper-out-home", "pinfail");
        script(
            &home.join("bin"),
            "docker-credential-pinfail",
            "echo '{\"Username\":\"u\",\"Secret\":\"SECRET-VALUE-H\"}'\necho HELPER-STDERR-MARK >&2\nexit 1",
        );
        let (bin, docker) = (
            home.join("bin").display().to_string(),
            home.join("docker").display().to_string(),
        );
        let vars = [("PATH", bin.as_str()), ("DOCKER_CONFIG", docker.as_str())];
        for debug in [true, false] {
            let argv: &[&str] = if debug {
                &["pin-toolkit", "--dry-run", "--debug"]
            } else {
                &["pin-toolkit", "--dry-run"]
            };
            let r = reg.uri();
            let out = run_tuned(&root, argv, &vars, move |env| {
                env.base_urls.registry.insert("store.example.com".into(), r);
            })
            .await;
            assert!(out.stdout.contains("unresolved: 1"), "{}", out.stdout);
            assert_no_secret(&out);
            assert_eq!(
                out.stderr.contains(
                    "pin-toolkit: debug: helper docker-credential-pinfail for store.example.com: exit status 1\n"
                ),
                debug,
                "{}",
                out.stderr
            );
        }
    }

    /// Smoke: a helper only in the scanned repo (and a relative PATH
    /// entry; PATH has an empty entry) never runs. In-process the OS cwd
    /// is the crate dir, so this cannot catch a probe of the OS cwd;
    /// `helper_program_probes_absolute_dirs_only` (pin-core) covers that.
    #[tokio::test]
    async fn cwd_helper_never_runs() {
        let reg = registry().await;
        let root = repo("debug-cwd-helper");
        write(
            &root,
            ".gitlab-ci.yml",
            "f:\n  image: store.example.com/o/s:1\n",
        );
        let marker = root.join("helper-ran");
        let body = format!(
            "echo ran > '{}'\necho '{{\"Username\":\"u\",\"Secret\":\"SECRET-VALUE-CWD\"}}'",
            marker.display()
        );
        script(&root, "docker-credential-pincwd", &body);
        script(&root.join("relbin"), "docker-credential-pincwd", &body);
        let home = store_only("debug-cwd-helper-home", "pincwd");
        let docker = home.join("docker").display().to_string();
        let vars = [("PATH", ":relbin:"), ("DOCKER_CONFIG", docker.as_str())];
        let r = reg.uri();
        let out = run_tuned(
            &root,
            &["pin-toolkit", "--dry-run", "--debug"],
            &vars,
            move |env| {
                env.base_urls.registry.insert("store.example.com".into(), r);
            },
        )
        .await;
        assert!(!marker.exists(), "the helper ran");
        assert_no_secret(&out);
        assert!(
            out.stderr.contains(
                "pin-toolkit: debug: helper docker-credential-pincwd for store.example.com: not found on PATH (absolute directories only)\n"
            ),
            "{}",
            out.stderr
        );
    }
}
