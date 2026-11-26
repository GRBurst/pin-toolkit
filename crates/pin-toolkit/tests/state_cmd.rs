//! M-R (P §9.10 "Moving answers into the configuration", §6.6; PD60):
//! the `config show` notice, `state export` and `state prune` end to end
//! on PT-C29's state file {A `always`, B `never`, C `always`}. The global
//! config and the state file live in a scratch folder; every test checks
//! that neither changes unless the command writes the state file.
#![cfg(unix)]

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pin_toolkit::Output;
use support::{ScriptedTerminal, repo, run_in, run_term_store, state_file, write};

const A: &str = "gitlab.example.com/group/app";
const B: &str = "gitlab.com/someone/stranger";
const C: &str = "gitlab.example.com/group/c";

/// Env changes of a run: a value sets the variable, `None` removes it.
type Set<'a> = &'a [(&'a str, Option<&'a str>)];

/// A scratch folder (with `.git`) holding the projects `a`, `b`, `c`
/// (and `c-link -> c`), the global config, the state and home folders.
struct Scene {
    dir: PathBuf,
}

impl Scene {
    fn new(name: &str) -> Self {
        let dir = repo(&format!("state-{name}"));
        for p in ["a", "b", "c"] {
            std::fs::create_dir_all(dir.join(p)).unwrap();
        }
        std::os::unix::fs::symlink(dir.join("c"), dir.join("c-link")).unwrap();
        Self { dir }
    }

    fn root(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The global config `version = 1` + `text`.
    fn global(&self, text: &str) {
        write(
            &self.dir,
            "xdg/pin-toolkit/config.toml",
            &format!("version = 1\n{text}"),
        );
    }

    fn global_path(&self) -> PathBuf {
        self.dir.join("xdg/pin-toolkit/config.toml")
    }

    /// The state file `version = 1` + `entries`.
    fn state(&self, entries: &str) {
        state_file(
            &self.dir,
            "state/pin-toolkit/remote-reads.toml",
            &format!("version = 1\n{entries}"),
        );
    }

    fn state_path(&self) -> PathBuf {
        self.dir.join("state/pin-toolkit/remote-reads.toml")
    }

    /// PT-C29's state: A `always`, B `never`, C `always`.
    fn abc(&self) -> String {
        [
            always(&self.root("a"), A),
            never(&self.root("b"), B),
            always(&self.root("c"), C),
        ]
        .concat()
    }

    /// The scene's env (`HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME`) with
    /// `set` applied (`None` removes the variable).
    fn env(&self, set: Set) -> BTreeMap<String, String> {
        let at = |rel: &str| self.dir.join(rel).display().to_string();
        let mut env = BTreeMap::from([
            ("HOME".to_string(), at("home")),
            ("XDG_CONFIG_HOME".to_string(), at("xdg")),
            ("XDG_STATE_HOME".to_string(), at("state")),
        ]);
        for (k, v) in set {
            match v {
                Some(v) => env.insert(k.to_string(), v.to_string()),
                None => env.remove(*k),
            };
        }
        env
    }

    /// `pin-toolkit {argv}` in the scene folder with [`Self::env`]`(set)`.
    async fn run(&self, argv: &[&str], set: Set<'_>) -> Output {
        let env = self.env(set);
        let vars: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let argv = [&["pin-toolkit"][..], argv].concat();
        run_in(&self.dir, &argv, &vars).await
    }

    /// [`Self::run`] with the store directory `store` (D255 seam) and no
    /// terminal.
    async fn run_store(&self, argv: &[&str], store: &Path) -> Output {
        let env = self.env(&[]);
        let vars: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let argv = [&["pin-toolkit"][..], argv].concat();
        let term = ScriptedTerminal::with(false, false, &[]);
        run_term_store(&self.dir, &argv, &vars, &term, |_| {}, store).await
    }

    /// The state file and the global config, bytes and mtimes (`None`
    /// for a file that does not exist).
    fn files(&self) -> [Option<(Vec<u8>, std::time::SystemTime)>; 2] {
        let at = |p: PathBuf| p.exists().then(|| snapshot(&p));
        [at(self.state_path()), at(self.global_path())]
    }
}

impl Drop for Scene {
    /// M-R.T36 (N9): the folder goes when the test ends.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `root` as a TOML string of the fixtures: a literal string, or, for a
/// path with a control character (which TOML literals reject), a basic
/// string with `\u` escapes (M-R.T36, L2).
fn lit(root: &Path) -> String {
    let text = root.display().to_string();
    if !text.chars().any(char::is_control) {
        return format!("'{text}'");
    }
    let escaped: String = (text.chars())
        .map(|c| {
            if c.is_control() {
                format!("\\u{:04X}", u32::from(c))
            } else {
                c.to_string()
            }
        })
        .collect();
    format!("\"{escaped}\"")
}

/// A remembered `always` for (`root`, `origin`): `own-path-api` on
/// `gitlab.example.com`.
fn always(root: &Path, origin: &str) -> String {
    format!(
        "[[repository]]\nroot = {}\norigin = '{origin}'\nanswer = \"always\"\n\
         reads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\"]\n\
         date = \"2026-11-21\"\n",
        lit(root)
    )
}

/// A remembered `never` for (`root`, `origin`).
fn never(root: &Path, origin: &str) -> String {
    format!(
        "[[repository]]\nroot = {}\norigin = '{origin}'\nanswer = \"never\"\n\
         date = \"2026-11-21\"\n",
        lit(root)
    )
}

/// A global `[[repo-remote-reads.{list}]]` entry for (`root`, `origin`)
/// with the extra lines `more`.
fn entry(list: &str, root: &Path, origin: &str, more: &str) -> String {
    format!(
        "[[repo-remote-reads.{list}]]\nroot = {}\norigin = '{origin}'\n{more}",
        lit(root)
    )
}

/// PT-C30's configuration: C's `allow` (`c` named as `c_root`) and a
/// `deny` for B narrowed to `own-path-api` (it does not cover a `never`).
fn pt_c30(s: &Scene, c_root: &str) -> String {
    [
        entry("allow", &s.root(c_root), C, ""),
        entry("deny", &s.root("b"), B, "reads = [\"own-path-api\"]\n"),
    ]
    .concat()
}

/// The bytes and mtime of `p`.
fn snapshot(p: &Path) -> (Vec<u8>, std::time::SystemTime) {
    let m = std::fs::symlink_metadata(p).unwrap();
    (std::fs::read(p).unwrap(), m.modified().unwrap())
}

/// The `config show` line right after the `# state.remote-reads-file`
/// line, and every line that mentions remembered answers.
fn after_state_line(out: &Output) -> (Option<String>, Vec<String>) {
    let lines: Vec<&str> = out.stdout.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("# state.remote-reads-file = "))
        .unwrap_or_else(|| panic!("no state line:\n{}", out.stdout));
    let next = lines.get(at + 1).map(|l| l.to_string());
    let notices = (lines.iter())
        .filter(|l| l.contains("remembered answer"))
        .map(|l| l.to_string())
        .collect();
    (next, notices)
}

/// The notice for `n` remembered answers not in the configuration.
fn notice(n: usize) -> String {
    let what = if n == 1 {
        "1 remembered answer is".to_string()
    } else {
        format!("{n} remembered answers are")
    };
    format!("# {what} not in your configuration; run pin-toolkit state export")
}

/// PT-C31 notice (M-R.T30, P §6.6, PD60; D265, D267, F.30): `config show`
/// counts the remembered answers not in the configuration, right after the
/// state-file line, with and without `--origin`; none in CI (I-CI: an
/// unparsable file gives no warning), none for a missing file; an `allow`
/// entry naming C's root through `c-link -> c` still holds C. The state
/// file and the global config are never written.
#[tokio::test]
async fn config_show_notice() {
    let s = Scene::new("config-show-notice");
    let show = |origin: bool| {
        if origin {
            vec!["config", "show", "--origin"]
        } else {
            vec!["config", "show"]
        }
    };
    s.state(&s.abc());
    let a_allow = entry("allow", &s.root("a"), A, "");
    let b_deny = entry("deny", &s.root("b"), B, "");
    let rows: [(&str, String, Option<usize>); 4] = [
        ("PT-C30", pt_c30(&s, "c"), Some(2)),
        ("A in the config", pt_c30(&s, "c") + &a_allow, Some(1)),
        ("every entry", pt_c30(&s, "c") + &a_allow + &b_deny, None),
        ("C through a link", pt_c30(&s, "c-link"), Some(2)),
    ];
    for (label, config, want) in rows {
        s.global(&config);
        let (state, global) = (snapshot(&s.state_path()), snapshot(&s.global_path()));
        for origin in [true, false] {
            let out = s.run(&show(origin), &[]).await;
            assert_eq!(out.code, 0, "{label}: {}", out.stderr);
            let (next, notices) = after_state_line(&out);
            match want {
                Some(n) => {
                    assert_eq!(next, Some(notice(n)), "{label} {origin}:\n{}", out.stdout);
                    assert_eq!(notices.len(), 1, "{label}: {notices:?}");
                }
                None => assert_eq!(notices, Vec::<String>::new(), "{label}"),
            }
            assert!(out.stdout.parse::<toml::Table>().is_ok(), "{label}: TOML");
        }
        assert_eq!(snapshot(&s.state_path()), state, "{label}: state untouched");
        assert_eq!(
            snapshot(&s.global_path()),
            global,
            "{label}: global untouched"
        );
    }
    s.global(&pt_c30(&s, "c"));
    let state = snapshot(&s.state_path());
    let out = s.run(&show(true), &[("CI", Some("true"))]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let (next, notices) = after_state_line(&out);
    let line = "# state.remote-reads-file = \"none\"  # not read in CI";
    assert!(out.stdout.lines().any(|l| l == line), "{}", out.stdout);
    assert!(notices.is_empty(), "CI: {notices:?}");
    assert!(!next.unwrap_or_default().contains("remembered"));
    assert_eq!(snapshot(&s.state_path()), state, "CI: state untouched");
    state_file(
        &s.dir,
        "state/pin-toolkit/remote-reads.toml",
        "not toml [\n",
    );
    let state = snapshot(&s.state_path());
    let out = s.run(&show(true), &[("CI", Some("true"))]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stderr.contains("remembered"), "CI: {}", out.stderr);
    assert!(after_state_line(&out).1.is_empty(), "CI unparsable");
    assert_eq!(snapshot(&s.state_path()), state, "CI: unparsable untouched");
    s.state(&s.abc());
    let homeless = [
        ("HOME", Some("/homeless-shelter")),
        ("XDG_STATE_HOME", None),
    ];
    let out = s.run(&show(true), &homeless).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(after_state_line(&out).1.is_empty(), "missing home");
}

/// The goldens of P §9.10 (PT-C29).
const TOML_GOLDEN: &str = include_str!("data/state-export.toml");
const NIX_GOLDEN: &str = include_str!("data/state-export.nix");

/// A golden with the scene's paths: A's and B's roots and the global
/// config.
fn golden(s: &Scene, text: &str) -> String {
    let at = |p: PathBuf| p.display().to_string();
    text.replace("/home/u/projects/app", &at(s.root("a")))
        .replace("/home/u/projects/stranger", &at(s.root("b")))
        .replace(
            "/home/u/.config/pin-toolkit/config.toml",
            &at(s.global_path()),
        )
}

/// `state export --all` of PT-C29's state: A, C, then B.
fn all_text(s: &Scene) -> String {
    let allow = |root: &str, origin: &str| {
        format!(
            "[[repo-remote-reads.allow]]\nroot = \"{}\"\norigin = \"{origin}\"\n\
             reads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\"]\n",
            s.root(root).display()
        )
    };
    format!(
        "# pin-toolkit state export --all: 3 remembered answers in {}\n\
         # Append to your global config.\n{}\n{}\n[[repo-remote-reads.deny]]\nroot = \"{}\"\n\
         origin = \"{B}\"\n",
        s.state_path().display(),
        allow("a", A),
        allow("c", C),
        s.root("b").display()
    )
}

/// PT-C29 (M-R.T31, P §9.10 state export; D254, D267, F.31): the
/// answers not in the global config, A and B, as the golden TOML and Nix
/// texts; `--all` adds C. C's `allow` naming its root through `c-link ->
/// c` still holds C.
#[tokio::test]
async fn export_default() {
    let s = Scene::new("export-default");
    s.state(&s.abc());
    for c_root in ["c", "c-link"] {
        s.global(&entry("allow", &s.root(c_root), C, ""));
        let out = s.run(&["state", "export"], &[]).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{c_root}");
        assert_eq!(out.stdout, golden(&s, TOML_GOLDEN), "{c_root}");
        let out = s.run(&["state", "export", "--format", "nix"], &[]).await;
        assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{c_root}");
        assert_eq!(out.stdout, golden(&s, NIX_GOLDEN), "{c_root}");
    }
    let out = s.run(&["state", "export", "--all"], &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""));
    assert_eq!(out.stdout, all_text(&s));
}

/// PT-C29 (M-R.T31, §13.3 order): the file's order does not matter.
#[tokio::test]
async fn export_order() {
    let s = Scene::new("export-order");
    s.global(&entry("allow", &s.root("c"), C, ""));
    let mut seen = Vec::new();
    let a = always(&s.root("a"), A);
    let b = never(&s.root("b"), B);
    let c = always(&s.root("c"), C);
    for order in [[&a, &b, &c], [&c, &b, &a], [&b, &c, &a]] {
        s.state(&order.map(String::as_str).concat());
        let mut outs = Vec::new();
        for flags in [&[][..], &["--all"], &["--format", "nix"]] {
            let out = s
                .run(&[&["state", "export"][..], flags].concat(), &[])
                .await;
            assert_eq!(out.code, 0, "{}", out.stderr);
            outs.push(out.stdout);
        }
        seen.push(outs);
    }
    assert_eq!(seen[0][0], golden(&s, TOML_GOLDEN));
    assert_eq!(seen[1], seen[0]);
    assert_eq!(seen[2], seen[0]);
}

/// PT-C29 (M-R.T31, D255, P8.1-11): without `--format`, Nix when the
/// global config is a link into the (fake) store or cannot be written,
/// else TOML, also without a global config.
#[tokio::test]
async fn export_format_default() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scene::new("export-format-default");
    s.state(&s.abc());
    let config = format!("version = 1\n{}", entry("allow", &s.root("c"), C, ""));
    s.global(&entry("allow", &s.root("c"), C, ""));
    let store = s.dir.join("store");
    let out = s.run_store(&["state", "export"], &store).await;
    assert_eq!(out.stdout, golden(&s, TOML_GOLDEN), "plain file");
    write(&store, "abc-config.toml", &config);
    std::fs::remove_file(s.global_path()).unwrap();
    std::os::unix::fs::symlink(store.join("abc-config.toml"), s.global_path()).unwrap();
    let out = s.run_store(&["state", "export"], &store).await;
    assert_eq!(out.stdout, golden(&s, NIX_GOLDEN), "store link");
    let out = s
        .run_store(&["state", "export", "--format", "toml"], &store)
        .await;
    assert_eq!(out.stdout, golden(&s, TOML_GOLDEN), "--format wins");
    std::fs::remove_file(s.global_path()).unwrap();
    s.global(&entry("allow", &s.root("c"), C, ""));
    let read_only = std::fs::Permissions::from_mode(0o444);
    std::fs::set_permissions(s.global_path(), read_only).unwrap();
    let probe = std::fs::OpenOptions::new()
        .append(true)
        .open(s.global_path());
    if probe.is_err() {
        let out = s.run_store(&["state", "export"], &store).await;
        assert_eq!(out.stdout, golden(&s, NIX_GOLDEN), "read-only file");
    } else {
        eprintln!("skipped: permissions do not apply (running as root?)");
    }
    std::fs::remove_file(s.global_path()).unwrap();
    let out = s.run_store(&["state", "export"], &store).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let first = format!(
        "# pin-toolkit state export: 3 remembered answers not in {}\n# Append to that file.\n",
        s.global_path().display()
    );
    assert!(
        out.stdout.starts_with(&first),
        "no global config:\n{}",
        out.stdout
    );
}

/// PT-C29 (M-R.T31, §13.3 round trip): the TOML output appended to the
/// global config holds every answer: `config show` exits 0 without the
/// notice, and `state export` has nothing left.
#[tokio::test]
async fn export_round_trip() {
    let s = Scene::new("export-round-trip");
    s.state(&s.abc());
    let config = entry("allow", &s.root("c"), C, "");
    s.global(&config);
    let out = s.run(&["state", "export"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let back: toml::Table = out.stdout.parse().unwrap();
    let rr = &back["repo-remote-reads"];
    let root = |list: &str| rr[list][0]["root"].as_str().map(String::from);
    assert_eq!(root("allow"), Some(s.root("a").display().to_string()));
    assert_eq!(root("deny"), Some(s.root("b").display().to_string()));
    s.global(&format!("{config}{}", out.stdout));
    let out = s.run(&["config", "show"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(after_state_line(&out).1.is_empty(), "{}", out.stdout);
    let out = s.run(&["state", "export"], &[]).await;
    let line = format!(
        "pin-toolkit: every remembered answer in {} is in your configuration\n",
        s.state_path().display()
    );
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "", line.as_str())
    );
}

/// PT-C29 errors (M-R.T31, P §9.10 Errors; I-CI, D257, D270, D275; plan
/// review M2): exit 2, stdout empty, nothing written; CI refused before
/// the file is opened; a file a run would ignore names the path and the
/// reason, never `tok` or the unknown read; a bad `--format` names the
/// flag and the two words, never the value.
#[tokio::test]
async fn export_errors() {
    let s = Scene::new("export-errors");
    s.global(&entry("allow", &s.root("c"), C, ""));
    let cannot = format!(
        "pin-toolkit: {}: remembered remote-read answers cannot be read (",
        s.state_path().display()
    );
    let token = format!(
        "[[repository]]\nroot = '{}'\norigin = 'https://u:tok@gitlab.example.com/g/a'\n\
         answer = \"never\"\ndate = \"2026-11-21\"\n",
        s.root("a").display()
    );
    let typo = format!(
        "[[repository]]\nroot = '{}'\norigin = '{A}'\nanswer = \"always\"\n\
         reads = [\"own-path-ap\"]\nhosts = [\"gitlab.example.com\"]\ndate = \"2026-11-21\"\n",
        s.root("a").display()
    );
    let ci = [("CI", Some("true"))];
    let format_error = "--format: expected toml or nix";
    // (label, the state entries (`None`: unparsable), flags, env, error)
    type Row<'a> = (&'a str, Option<String>, &'a [&'a str], Set<'a>, &'a str);
    let rows: [Row; 7] = [
        (
            "CI",
            None,
            &[],
            &ci,
            "pin-toolkit: error: the remote-read state is not used in CI",
        ),
        ("unparsable", None, &[], &[], &cannot),
        ("origin with a token", Some(token), &[], &[], &cannot),
        ("unknown read", Some(typo), &[], &[], &cannot),
        (
            "--format yaml",
            Some(s.abc()),
            &["--format", "yaml"],
            &[],
            format_error,
        ),
        (
            "--format secret",
            Some(s.abc()),
            &["--format", "glpat-tok\u{1b}[2J"],
            &[],
            format_error,
        ),
        (
            "--only",
            Some(s.abc()),
            &["--only", "gitlab-ci"],
            &[],
            "cannot be combined with `state export`",
        ),
    ];
    for (label, entries, flags, set, want) in rows {
        match entries {
            Some(e) => s.state(&e),
            None => state_file(
                &s.dir,
                "state/pin-toolkit/remote-reads.toml",
                "not toml [\n",
            ),
        }
        let before = s.files();
        let out = s
            .run(&[&["state", "export"][..], flags].concat(), set)
            .await;
        assert_eq!(
            (out.code, out.stdout.as_str()),
            (2, ""),
            "{label}: {}",
            out.stderr
        );
        assert!(out.stderr.contains(want), "{label}: {}", out.stderr);
        let leaked = out.stderr.replace("own-path-api", "");
        assert!(!leaked.contains("tok"), "{label}: {}", out.stderr);
        assert!(!leaked.contains("own-path-ap"), "{label}: {}", out.stderr);
        assert!(!out.stderr.contains("yaml"), "{label}: {}", out.stderr);
        assert!(!out.stderr.contains('\u{1b}'), "{label}: {}", out.stderr);
        if label == "CI" {
            assert!(!out.stderr.contains("cannot be read"), "{}", out.stderr);
        }
        assert_eq!(s.files(), before, "{label}: nothing written");
    }
}

/// PT-C29 stale roots (M-R.T31, P8.1-9, rev 8.1 L7): an entry whose root
/// does not exist is preceded by `# root no longer exists` in both
/// formats; the TOML still parses back to the same roots.
#[tokio::test]
async fn export_stale_root() {
    let s = Scene::new("export-stale-root");
    let gone = s.root("gone");
    s.state(&[always(&gone, A), never(&s.root("b"), B)].concat());
    s.global("");
    let out = s.run(&["state", "export"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let lines: Vec<&str> = out.stdout.lines().collect();
    let at = |prefix: &str| lines.iter().position(|l| l.starts_with(prefix)).unwrap();
    let allow = at("[[repo-remote-reads.allow]]");
    assert_eq!(
        lines[allow - 1],
        "# root no longer exists",
        "{}",
        out.stdout
    );
    assert_eq!(lines[allow + 1], format!("root = \"{}\"", gone.display()));
    let deny = at("[[repo-remote-reads.deny]]");
    assert_ne!(lines[deny - 1], "# root no longer exists", "{}", out.stdout);
    assert_eq!(out.stdout.matches("# root no longer exists").count(), 1);
    let back: toml::Table = out.stdout.parse().unwrap();
    let root = back["repo-remote-reads"]["allow"][0]["root"].as_str();
    assert_eq!(root, Some(gone.display().to_string().as_str()));
    let out = s.run(&["state", "export", "--format", "nix"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let lines: Vec<&str> = out.stdout.lines().collect();
    let entry = format!("    {{ root = \"{}\";", gone.display());
    let at = lines.iter().position(|l| l.starts_with(&entry)).unwrap();
    assert_eq!(
        lines[at - 1],
        "    # root no longer exists",
        "{}",
        out.stdout
    );
    assert_eq!(out.stdout.matches("# root no longer exists").count(), 1);
}

/// PT-C29 nothing to export (M-R.T31, P §9.10): no file, a file without
/// entries, every entry in the configuration → stdout empty, the stderr
/// line, exit 0; `--all` still prints every entry.
#[tokio::test]
async fn export_nothing() {
    let s = Scene::new("export-nothing");
    s.global(
        &[
            entry("allow", &s.root("a"), A, ""),
            entry("deny", &s.root("b"), B, ""),
            entry("allow", &s.root("c"), C, ""),
        ]
        .concat(),
    );
    let path = s.state_path().display().to_string();
    let none = format!("pin-toolkit: no remembered answers in {path}\n");
    let out = s.run(&["state", "export"], &[]).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "", none.as_str())
    );
    assert!(!s.state_path().exists(), "export never creates the file");
    s.state("");
    let out = s.run(&["state", "export", "--all"], &[]).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "", none.as_str())
    );
    s.state(&s.abc());
    let every =
        format!("pin-toolkit: every remembered answer in {path} is in your configuration\n");
    let out = s.run(&["state", "export"], &[]).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "", every.as_str())
    );
    let out = s.run(&["state", "export", "--all"], &[]).await;
    assert_eq!((out.code, out.stdout), (0, all_text(&s)));
}

/// I-NOCONFIGWRITE (M-R.T31): `state export` never writes the state file
/// or the global config, in any variant.
#[tokio::test]
async fn export_never_writes() {
    let s = Scene::new("export-never-writes");
    s.global(&entry("allow", &s.root("c"), C, ""));
    let variants: [(&[&str], Set); 6] = [
        (&[], &[]),
        (&["--all"], &[]),
        (&["--format", "nix"], &[]),
        (&["--format", "toml", "--all"], &[]),
        (&["--format", "yaml"], &[]),
        (&[], &[("CI", Some("1"))]),
    ];
    for state in [s.abc(), String::new(), "not toml [\n".to_string()] {
        if state.starts_with("not toml") {
            state_file(&s.dir, "state/pin-toolkit/remote-reads.toml", &state);
        } else {
            s.state(&state);
        }
        for (flags, set) in variants {
            let before = s.files();
            let out = s
                .run(&[&["state", "export"][..], flags].concat(), set)
                .await;
            assert!(out.code == 0 || out.code == 2, "{flags:?}: {}", out.stderr);
            assert_eq!(s.files(), before, "{flags:?} {set:?}");
        }
    }
}

/// P §12.1 (M-R.T31): the `state` help names README "Remote reads".
#[tokio::test]
async fn state_help_names_readme() {
    let s = Scene::new("state-help");
    for argv in [
        &["state", "--help"][..],
        &["state", "export", "--help"],
        &["state", "prune", "--help"],
    ] {
        let out = s.run(argv, &[]).await;
        assert_eq!(out.code, 0, "{argv:?}: {}", out.stderr);
        assert!(
            out.stdout.contains("README \"Remote reads\""),
            "{argv:?}: {}",
            out.stdout
        );
    }
    let out = s.run(&["state", "export", "--help"], &[]).await;
    assert!(out.stdout.contains("--format"), "{}", out.stdout);
    assert!(out.stdout.contains("--all"), "{}", out.stdout);
}

/// `state prune`'s last line for `n` of `m` removed.
fn pruned(s: &Scene, n: usize, m: usize) -> String {
    let noun = if m == 1 { "answer" } else { "answers" };
    format!(
        "{n} of {m} remembered {noun} removed; {} remain in {}\n",
        m - n,
        s.state_path().display()
    )
}

/// `removed {answer}: {origin} at {root}` for the scene's `root`.
fn removed(s: &Scene, answer: &str, origin: &str, root: &str) -> String {
    format!("removed {answer}: {origin} at {}\n", s.root(root).display())
}

/// The (root, origin) pairs of the state file, sorted.
fn kept(s: &Scene) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(s.state_path()).unwrap();
    let t: toml::Table = text.parse().unwrap();
    let mut out: Vec<(String, String)> = (t["repository"].as_array().unwrap().iter())
        .map(|e| {
            let field = |k: &str| e[k].as_str().unwrap().to_string();
            (field("root"), field("origin"))
        })
        .collect();
    out.sort();
    out
}

/// `state prune` in `s` with the global config `config`: exit 0, empty
/// stderr, the global config unchanged; its stdout.
async fn prune(s: &Scene, config: &str) -> String {
    s.global(config);
    let global = snapshot(&s.global_path());
    let out = s.run(&["state", "prune"], &[]).await;
    assert_eq!((out.code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    assert_eq!(
        snapshot(&s.global_path()),
        global,
        "the global config is never written"
    );
    out.stdout
}

/// PT-C30 (M-R.T32, P §9.10 state prune; D253, F.32): only C is in the
/// configuration, so only C is removed; A and B stay.
#[tokio::test]
async fn prune_basic() {
    let s = Scene::new("prune-basic");
    s.state(&s.abc());
    let out = prune(&s, &pt_c30(&s, "c")).await;
    assert_eq!(out, removed(&s, "always", C, "c") + &pruned(&s, 1, 3));
    let at = |r: &str, o: &str| (s.root(r).display().to_string(), o.to_string());
    assert_eq!(kept(&s), [at("a", A), at("b", B)]);
}

/// PT-C30 (M-R.T32, P21): a `deny` with `reads` or `hosts` does not hold
/// a `never` (it covers fewer requests); a plain `deny` does.
#[tokio::test]
async fn prune_narrow_deny() {
    let s = Scene::new("prune-narrow-deny");
    for more in [
        "reads = [\"own-path-api\"]\n",
        "hosts = [\"gitlab.example.com\"]\n",
    ] {
        s.state(&s.abc());
        let out = prune(&s, &entry("deny", &s.root("b"), B, more)).await;
        assert_eq!(out, pruned(&s, 0, 3), "{more}");
    }
    let out = prune(&s, &entry("deny", &s.root("b"), B, "")).await;
    assert_eq!(out, removed(&s, "never", B, "b") + &pruned(&s, 1, 3));
}

/// PT-C30 (M-R.T32): an `allow` that lists more reads and hosts than A's
/// answer holds A: A and C removed.
#[tokio::test]
async fn prune_superset() {
    let s = Scene::new("prune-superset");
    s.state(&s.abc());
    let wide =
        "reads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\", \"other.example.com\"]\n";
    let config = pt_c30(&s, "c") + &entry("allow", &s.root("a"), A, wide);
    let out = prune(&s, &config).await;
    let want = removed(&s, "always", A, "a") + &removed(&s, "always", C, "c");
    assert_eq!(out, want + &pruned(&s, 2, 3));
    assert_eq!(
        kept(&s),
        [(s.root("b").display().to_string(), B.to_string())]
    );
    // A narrower allow (another host only) does not hold A.
    s.state(&s.abc());
    let other = "hosts = [\"other.example.com\"]\n";
    let config = pt_c30(&s, "c") + &entry("allow", &s.root("a"), A, other);
    assert_eq!(
        prune(&s, &config).await,
        removed(&s, "always", C, "c") + &pruned(&s, 1, 3)
    );
}

/// PT-C30 (M-R.T32): every entry in the configuration → the file is
/// deleted.
#[tokio::test]
async fn prune_all() {
    let s = Scene::new("prune-all");
    s.state(&s.abc());
    let config = [
        entry("allow", &s.root("a"), A, ""),
        entry("deny", &s.root("b"), B, ""),
        entry("allow", &s.root("c"), C, ""),
    ]
    .concat();
    let out = prune(&s, &config).await;
    let want = removed(&s, "always", A, "a")
        + &removed(&s, "never", B, "b")
        + &removed(&s, "always", C, "c")
        + &pruned(&s, 3, 3);
    assert_eq!(out, want);
    assert!(!s.state_path().exists(), "the file is gone");
    assert!(
        s.state_path().parent().unwrap().is_dir(),
        "the directory stays"
    );
}

/// PT-C30 (M-R.T32): nothing in the configuration → `0 of 3`, the file
/// not rewritten (bytes and mtime); no file → the stderr line.
#[tokio::test]
async fn prune_nothing() {
    let s = Scene::new("prune-nothing");
    s.state(&s.abc());
    let before = snapshot(&s.state_path());
    assert_eq!(prune(&s, "").await, pruned(&s, 0, 3));
    assert_eq!(snapshot(&s.state_path()), before, "not rewritten");
    std::fs::remove_file(s.state_path()).unwrap();
    let out = s.run(&["state", "prune"], &[]).await;
    let none = format!(
        "pin-toolkit: no remembered answers in {}\n",
        s.state_path().display()
    );
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "", none.as_str())
    );
    assert!(!s.state_path().exists(), "prune never creates the file");
}

/// PT-C30 (M-R.T32, P §9.10 Errors): a state directory that cannot be
/// written → exit 2, stdout empty, the file unchanged.
#[tokio::test]
async fn prune_readonly() {
    use std::os::unix::fs::PermissionsExt;
    let s = Scene::new("prune-readonly");
    s.state(&s.abc());
    s.global(&pt_c30(&s, "c"));
    let dir = s.state_path().parent().unwrap().to_path_buf();
    let mode = |m: u32| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m));
    mode(0o500).unwrap();
    if std::fs::File::create(dir.join("probe")).is_ok() {
        mode(0o755).unwrap();
        eprintln!("skipped: permissions do not apply (running as root?)");
        return;
    }
    let before = s.files();
    let out = s.run(&["state", "prune"], &[]).await;
    let after = s.files();
    mode(0o700).unwrap();
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    let want = format!(
        "pin-toolkit: {}: remembered remote-read answers cannot be written (",
        s.state_path().display()
    );
    assert!(out.stderr.contains(&want), "{}", out.stderr);
    assert_eq!(after, before, "the file unchanged");
}

/// PT-C30 CI (M-R.T32, I-CI, PD67): exit 2 without opening the state
/// file: an unparsable fixture gives no "cannot be read", a prunable one
/// stays as it is.
#[tokio::test]
async fn prune_ci() {
    let s = Scene::new("prune-ci");
    s.global(&pt_c30(&s, "c"));
    for state in [None, Some(s.abc())] {
        match &state {
            Some(e) => s.state(e),
            None => state_file(
                &s.dir,
                "state/pin-toolkit/remote-reads.toml",
                "not toml [\n",
            ),
        }
        let before = s.files();
        let out = s.run(&["state", "prune"], &[("CI", Some("true"))]).await;
        assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
        let want = "pin-toolkit: error: the remote-read state is not used in CI";
        assert!(out.stderr.contains(want), "{}", out.stderr);
        assert!(!out.stderr.contains("cannot be read"), "{}", out.stderr);
        assert_eq!(s.files(), before, "{state:?}: untouched");
    }
}

/// D267 (M-R.T32, plan review H1, P30): C's `allow` naming its root
/// through `c-link -> c` holds C, so C is removed.
#[tokio::test]
async fn prune_symlinked_root() {
    let s = Scene::new("prune-symlinked-root");
    s.state(&s.abc());
    let out = prune(&s, &pt_c30(&s, "c-link")).await;
    assert_eq!(out, removed(&s, "always", C, "c") + &pruned(&s, 1, 3));
}

/// §13.3 (M-R.T32): ∀ configuration C over a state S with quotes,
/// backslashes, `${`, non-ASCII and a stale root: `state prune` keeps
/// every entry not in C; then, after appending `state export`'s TOML to
/// the global config, the notice count is 0 and `state prune` removes
/// exactly the exported entries; no `state` command writes the global
/// config.
#[tokio::test]
async fn prune_property() {
    let s = Scene::new("prune-property");
    let odd = s.root("q\"b\\s${x}ü");
    std::fs::create_dir_all(&odd).unwrap();
    let gone = s.root("gone");
    let state = [
        s.abc(),
        always(&odd, "gitlab.example.com/g/odd"),
        never(&gone, ""),
    ]
    .concat();
    let all = [
        (s.root("a"), A),
        (s.root("b"), B),
        (s.root("c"), C),
        (odd.clone(), "gitlab.example.com/g/odd"),
        (gone.clone(), ""),
    ];
    let configs = [
        String::new(),
        pt_c30(&s, "c"),
        pt_c30(&s, "c-link") + &entry("allow", &s.root("a"), A, ""),
        entry("deny", &gone, "", "") + &entry("allow", &odd, "gitlab.example.com/g/odd", ""),
    ];
    let pair = |root: &Path, origin: &str| (root.display().to_string(), origin.to_string());
    for config in configs {
        s.state(&state);
        // What `config show` counts before any prune: the entries not in C.
        s.global(&config);
        let out = s.run(&["state", "export", "--format", "toml"], &[]).await;
        let outside = exported(&out.stdout);
        let first = prune(&s, &config).await;
        let mut kept_now = if s.state_path().exists() {
            kept(&s)
        } else {
            vec![]
        };
        kept_now.sort();
        assert_eq!(
            kept_now, outside,
            "prune keeps exactly what is not in C:\n{first}"
        );
        let removed_first = removed_pairs(&first);
        let mut union: Vec<_> = removed_first.iter().chain(&outside).cloned().collect();
        union.sort();
        let mut every: Vec<_> = all.iter().map(|(r, o)| pair(r, o)).collect();
        every.sort();
        assert_eq!(union, every, "{config}");
        if outside.is_empty() {
            continue;
        }
        let out = s.run(&["state", "export", "--format", "toml"], &[]).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let appended = format!("{config}{}", out.stdout);
        s.global(&appended);
        let shown = s.run(&["config", "show"], &[]).await;
        assert_eq!(shown.code, 0, "{}", shown.stderr);
        assert!(
            after_state_line(&shown).1.is_empty(),
            "notice: {}",
            shown.stdout
        );
        let second = prune(&s, &appended).await;
        assert_eq!(removed_pairs(&second), outside, "{config}\n{second}");
        assert!(
            !s.state_path().exists(),
            "{config}: every entry is in C now"
        );
    }
}

/// The sorted (root, origin) pairs of `state export --format toml`.
fn exported(stdout: &str) -> Vec<(String, String)> {
    if stdout.is_empty() {
        return vec![];
    }
    let t: toml::Table = stdout.parse().unwrap();
    let rr = t["repo-remote-reads"].as_table().unwrap();
    let mut out: Vec<(String, String)> = (rr.values())
        .flat_map(|list| list.as_array().unwrap().iter())
        .map(|e| {
            let field = |k: &str| e[k].as_str().unwrap().to_string();
            (field("root"), field("origin"))
        })
        .collect();
    out.sort();
    out
}

/// The sorted (root, origin) pairs of `state prune`'s `removed` lines.
fn removed_pairs(stdout: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = (stdout.lines())
        .filter_map(|l| l.strip_prefix("removed "))
        .map(|l| {
            let (_, rest) = l.split_once(": ").unwrap();
            let (origin, root) = rest.split_once(" at ").unwrap();
            (root.to_string(), origin.to_string())
        })
        .collect();
    out.sort();
    out
}

/// M-R.T36 (N9): a scene's folder is removed when the test ends.
#[test]
fn scene_folder_is_removed() {
    let dir = {
        let s = Scene::new("scene-cleanup");
        assert!(s.dir.is_dir());
        s.dir.clone()
    };
    assert!(!dir.exists(), "{}", dir.display());
}

/// M-R.T36 (N4, N5, D255): the header counts the answers in the singular
/// for one; `--no-config` names no global file it did not read.
#[tokio::test]
async fn export_header_wording() {
    let s = Scene::new("export-header-wording");
    s.state(&s.abc());
    s.global(
        &[
            entry("allow", &s.root("a"), A, ""),
            entry("allow", &s.root("c"), C, ""),
        ]
        .concat(),
    );
    let out = s.run(&["state", "export"], &[]).await;
    let first = format!(
        "# pin-toolkit state export: 1 remembered answer not in {}",
        s.global_path().display()
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        out.stdout.lines().next(),
        Some(first.as_str()),
        "{}",
        out.stdout
    );
    s.state(&never(&s.root("b"), B));
    let out = s.run(&["state", "export", "--all"], &[]).await;
    let first = format!(
        "# pin-toolkit state export --all: 1 remembered answer in {}",
        s.state_path().display()
    );
    assert_eq!(
        out.stdout.lines().next(),
        Some(first.as_str()),
        "{}",
        out.stdout
    );
    s.state(&s.abc());
    s.global(&[entry("allow", &s.root("c"), C, "")].concat());
    let out = s.run(&["--no-config", "state", "export"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(
        lines.first(),
        Some(
            &"# pin-toolkit state export: 3 remembered answers (--no-config: the global config is not read)"
        ),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains(&s.global_path().display().to_string()),
        "names the unread file: {}",
        out.stdout
    );
    assert!(
        out.stdout.contains(&format!("origin = \"{C}\"")),
        "{}",
        out.stdout
    );
}

/// M-R.T36 (L3, D257): the `state` commands read only the global file: a
/// missing named file (`--config`, `PIN_TOOLKIT_CONFIG`) and a bad env
/// mode change nothing; `--no-config` leaves every answer outside.
#[tokio::test]
async fn state_cmds_read_only_the_global_file() {
    let s = Scene::new("state-global-only");
    s.state(&s.abc());
    s.global(&entry("allow", &s.root("c"), C, ""));
    let base = s.run(&["state", "export"], &[]).await;
    assert_eq!(
        (base.code, base.stderr.as_str()),
        (0, ""),
        "{}",
        base.stderr
    );
    let missing = s.dir.join("missing.toml").display().to_string();
    let outs = [
        s.run(&["--config", missing.as_str(), "state", "export"], &[])
            .await,
        s.run(
            &["state", "export"],
            &[("PIN_TOOLKIT_CONFIG", Some(missing.as_str()))],
        )
        .await,
        s.run(
            &["state", "export"],
            &[("PIN_TOOLKIT_REPO_REMOTE_READS", Some("bogus"))],
        )
        .await,
    ];
    for out in outs {
        assert_eq!(
            (out.code, &out.stdout, &out.stderr),
            (base.code, &base.stdout, &base.stderr)
        );
    }
    let out = s.run(&["--no-config", "state", "export"], &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    for origin in [A, B, C] {
        assert!(
            out.stdout.contains(&format!("origin = \"{origin}\"")),
            "{origin}: {}",
            out.stdout
        );
    }
}

/// M-R.T36 (L2, P §9.10): every path `state export` and `state prune` print
/// goes through `escape`. The roots and the config entries cannot hold a
/// control character (D251), so the XDG folders carry it.
#[tokio::test]
async fn state_output_escapes_paths() {
    let s = Scene::new("state-escape");
    let cfg = s.dir.join("xdg\u{1b}[2J");
    let state = s.dir.join("state\u{1b}[2J");
    let set = [
        ("XDG_CONFIG_HOME", Some(cfg.to_str().unwrap())),
        ("XDG_STATE_HOME", Some(state.to_str().unwrap())),
    ];
    let global = cfg.join("pin-toolkit/config.toml");
    let file = state.join("pin-toolkit/remote-reads.toml");
    let put_global = |text: &str| {
        write(
            &cfg,
            "pin-toolkit/config.toml",
            &format!("version = 1\n{text}"),
        )
    };
    let put_state = |text: &str| {
        state_file(
            &state,
            "pin-toolkit/remote-reads.toml",
            &format!("version = 1\n{text}"),
        )
    };
    let raw = '\u{1b}';
    let e = |p: &Path| pin_core::term::escape(&p.display().to_string()).into_owned();
    put_state(&s.abc());
    put_global(&entry("allow", &s.root("c"), C, ""));
    let out = s.run(&["state", "export"], &set).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains(&e(&global)), "{}", out.stdout);
    assert!(!out.stdout.contains(raw), "{:?}", out.stdout);
    let out = s.run(&["state", "export", "--all"], &set).await;
    assert!(out.stdout.contains(&e(&file)), "{}", out.stdout);
    assert!(!out.stdout.contains(raw), "{:?}", out.stdout);
    let out = s.run(&["state", "prune"], &set).await;
    assert!(
        out.stdout.starts_with(&removed(&s, "always", C, "c")),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains(&format!("remain in {}\n", e(&file))),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains(raw), "{:?}", out.stdout);
    put_state(&s.abc());
    put_global(
        &[
            entry("allow", &s.root("a"), A, ""),
            entry("deny", &s.root("b"), B, ""),
            entry("allow", &s.root("c"), C, ""),
        ]
        .concat(),
    );
    let out = s.run(&["state", "export"], &set).await;
    let every = format!(
        "every remembered answer in {} is in your configuration\n",
        e(&file)
    );
    assert!(out.stderr.ends_with(&every), "{}", out.stderr);
    assert!(!out.stderr.contains(raw), "{:?}", out.stderr);
    std::fs::remove_file(&file).unwrap();
    let out = s.run(&["state", "export"], &set).await;
    let none = format!("pin-toolkit: no remembered answers in {}\n", e(&file));
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "", none.as_str())
    );
    assert!(!out.stderr.contains(raw), "{:?}", out.stderr);
}

/// M-R.T36 (N1, P §9.10): `state prune` lists the removed answers sorted by
/// (root, origin), whatever the order of the file.
#[tokio::test]
async fn prune_lists_in_order() {
    let s = Scene::new("prune-order");
    let state = [
        always(&s.root("c"), C),
        always(&s.root("a"), A),
        never(&s.root("b"), B),
    ];
    s.state(&state.concat());
    let config = [
        entry("allow", &s.root("a"), A, ""),
        entry("allow", &s.root("c"), C, ""),
    ];
    let out = prune(&s, &config.concat()).await;
    let want = removed(&s, "always", A, "a") + &removed(&s, "always", C, "c") + &pruned(&s, 2, 3);
    assert_eq!(out, want);
}
