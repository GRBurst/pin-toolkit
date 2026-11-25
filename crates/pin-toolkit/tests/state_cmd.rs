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
use support::{repo, run_in, write};

const A: &str = "gitlab.example.com/group/app";
const B: &str = "gitlab.com/someone/stranger";
const C: &str = "gitlab.example.com/group/c";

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
        write(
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
    fn env(&self, set: &[(&str, Option<&str>)]) -> BTreeMap<String, String> {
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
    async fn run(&self, argv: &[&str], set: &[(&str, Option<&str>)]) -> Output {
        let env = self.env(set);
        let vars: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let argv = [&["pin-toolkit"][..], argv].concat();
        run_in(&self.dir, &argv, &vars).await
    }
}

/// A remembered `always` for (`root`, `origin`): `own-path-api` on
/// `gitlab.example.com`.
fn always(root: &Path, origin: &str) -> String {
    format!(
        "[[repository]]\nroot = '{}'\norigin = '{origin}'\nanswer = \"always\"\n\
         reads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\"]\n\
         date = \"2026-11-21\"\n",
        root.display()
    )
}

/// A remembered `never` for (`root`, `origin`).
fn never(root: &Path, origin: &str) -> String {
    format!(
        "[[repository]]\nroot = '{}'\norigin = '{origin}'\nanswer = \"never\"\n\
         date = \"2026-11-21\"\n",
        root.display()
    )
}

/// A global `[[repo-remote-reads.{list}]]` entry for (`root`, `origin`)
/// with the extra lines `more`.
fn entry(list: &str, root: &Path, origin: &str, more: &str) -> String {
    format!(
        "[[repo-remote-reads.{list}]]\nroot = '{}'\norigin = '{origin}'\n{more}",
        root.display()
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
    write(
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
