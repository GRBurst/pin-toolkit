//! Group configs (P §6.1–§6.5, M-G): `.pin-toolkit.toml` files in trusted
//! folders between `$HOME` and a project, outside CI. The scratch home
//! comes from `support::home_tree`, the run's env from `support::home_env`.
//! The runs pin `.gitlab-ci.yml` files: the `gitlab-ci` plugin only.
#![cfg(feature = "gitlab-ci")]

mod support;

use std::path::{Path, PathBuf};

use pin_toolkit::Output;
use pin_toolkit::config::Owner;
use support::{Scratch, global_toml, home_env, home_tree, run_group, run_group_seamed, write};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A global config trusting `~/projects` (G).
const TRUSTED: &str = "version = 1\ntrusted-groups = [\"~/projects\"]\n";
/// Nested trusted groups `~/projects` and `~/projects/g`, both listed: a
/// file in a folder neither lists would be the repository's own, gated
/// (T35a D608, T39a D609).
const NESTED: &str = "version = 1\ntrusted-groups = [\"~/projects\", \"~/projects/g\"]\n";
/// A group or repository file setting `pin.style`.
fn style(s: &str) -> String {
    format!("version = 1\n[pin]\nstyle = \"{s}\"\n")
}

/// The digest the registry fake serves for every manifest.
const DIGEST: &str = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// A repository at `dir` (`.git`) whose CI file uses `image`.
fn repo_at(dir: &Path, image: &str) -> PathBuf {
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    write(dir, ".gitlab-ci.yml", &format!("image: {image}\n"));
    dir.to_path_buf()
}

fn ci_file(root: &Path) -> String {
    std::fs::read_to_string(root.join(".gitlab-ci.yml")).unwrap()
}

/// `pin-toolkit argv` in `cwd` with `home` as `$HOME` (`CI` empty, plus
/// `extra`), `.git` lookups stopped at the scratch root (loose folders
/// stay loose), Docker Hub answered by a fake serving [`DIGEST`].
async fn run(cwd: &Path, argv: &[&str], home: &Path, extra: &[(&str, &str)]) -> Output {
    run_owned(cwd, argv, home, extra, None).await
}

/// [`run`] with the owner of config files and `.git` entries replaced by
/// `owner` (the seam of D178, D182), if given.
async fn run_owned(
    cwd: &Path,
    argv: &[&str],
    home: &Path,
    extra: &[(&str, &str)],
    owner: Option<fn(&Path) -> Owner>,
) -> Output {
    let server = MockServer::start().await;
    Mock::given(path_regex(r"^/v2/.+/manifests/.+$"))
        .respond_with(ResponseTemplate::new(200).insert_header("docker-content-digest", DIGEST))
        .mount(&server)
        .await;
    let mut vars = home_env(home, "");
    vars.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let pairs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut all = vec!["pin-toolkit"];
    all.extend_from_slice(argv);
    let base = server.uri();
    let fakes = support::fakes(base.clone(), base.clone());
    // `gitlab.other.example`: the primary host of the scenes that set one.
    let tune = move |env: &mut pin_core::run::ResolverEnv| {
        fakes(env);
        let other = "gitlab.other.example".to_string();
        env.base_urls.gitlab.insert(other, base);
    };
    match owner {
        Some(owner) => run_group_seamed(cwd, &all, &pairs, tune, owner).await,
        None => run_group(cwd, &all, &pairs, tune).await,
    }
}

/// PT-G1 (P §6.1, §6.2): a trusted group's file applies to every
/// repository below it; a repository's own file overrides it.
#[tokio::test]
async fn group_applies_repo_overrides() {
    let (_dir, home) = home_tree("group-applies");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", &style("off"));
    let a = repo_at(&g.join("a"), "alpine:3.19");
    write(&a, ".pin-toolkit.toml", &style("digest"));
    let b = repo_at(&g.join("b"), "node:20");

    let out = run(&g, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        ci_file(&a),
        format!("image: alpine:3.19@{DIGEST}\n"),
        "{}",
        out.stderr
    );
    assert_eq!(ci_file(&b), "image: node:20\n", "{}", out.stderr);

    let out = run(&b, &["config", "show", "--origin"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let s = &out.stdout;
    assert!(s.contains("pin.style = \"off\"  # group\n"), "{s}");
    let files = "# config.group-files = [\"../.pin-toolkit.toml\"]  # group\n";
    assert!(s.contains(files), "{s}");
    let out = run(&a, &["config", "show", "--origin"], &home, &[]).await;
    assert!(
        out.stdout.contains("pin.style = \"digest\"  # repo\n"),
        "{}",
        out.stdout
    );
}

/// D595: a repository reached through a symbolic link to its parent
/// folder (`link -> home/projects`), by an explicit path or as the cwd,
/// still gets its group's file: the root is canonicalised once and the
/// group file opened beneath the canonical folders (no link refused).
#[cfg(unix)]
#[tokio::test]
async fn group_config_through_symlinked_parent() {
    let (dir, home) = home_tree("group-symlinked-parent");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", &style("off"));
    let b = repo_at(&g.join("b"), "node:20");
    let link = dir.join("link");
    std::os::unix::fs::symlink(&g, &link).unwrap();

    let out = run(&dir, &["link/b/.gitlab-ci.yml"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stderr.contains("symbolic link"), "{}", out.stderr);
    assert_eq!(ci_file(&b), "image: node:20\n", "{}", out.stderr);

    let out = run(&link.join("b"), &["config", "show", "--origin"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout.contains("pin.style = \"off\"  # group\n"),
        "{}",
        out.stdout
    );
}

/// A group file with a trust key (a repository file's config error,
/// D524) and `pin.style = "off"`.
const TRUST_OFF: &str =
    "version = 1\ntrusted-registries = [\"r.example/x\"]\n[pin]\nstyle = \"off\"\n";

/// PT-G16 (PD46, D523, D592, D593; §L L2): a loose project's own file in
/// a trusted group is its innermost group layer: the loose files of G and
/// the repository `G/a` both get G's file as `# group`, its trust key
/// applied, no error. In CI with a named global listing G but no opt-in
/// it is ignored for both; in CI unnamed it is G's repository layer (the
/// trust key is G's config error) and `a` runs without a group. G itself
/// is listed, so its file is trusted for G too (T35c, D605): a local
/// `sources` path in it is a group entry for G and `a` (noted, not read,
/// D480). The file of the loose `G/l`, not listed, is gated: a local path
/// there is S27's config error for `l` only (D593).
#[tokio::test]
async fn loose_project_in_trusted_group() {
    let (_dir, home) = home_tree("loose-in-group");
    let global = global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", TRUST_OFF);
    write(&g, ".gitlab-ci.yml", "image: alpine:3.19\n");
    let a = repo_at(&g.join("a"), "node:20");
    let show = ["config", "show", "--origin"];
    let off = "pin.style = \"off\"  # group\n";
    let trust = "trusted-registries = [\"r.example/x\"]  # group\n";

    let out = run(&g, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(ci_file(&g), "image: alpine:3.19\n", "{}", out.stderr);
    assert_eq!(ci_file(&a), "image: node:20\n", "{}", out.stderr);
    for cwd in [&g, &a] {
        let out = run(cwd, &show, &home, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert!(out.stdout.contains(off), "{}", out.stdout);
        assert!(out.stdout.contains(trust), "{}", out.stdout);
    }

    // CI, the global named, no opt-in: ignored for both.
    let ci = [("CI", "true")];
    let named = global.display().to_string();
    for cwd in [&g, &a] {
        let argv = ["--global-config", &named, "config", "show", "--origin"];
        let out = run(cwd, &argv, &home, &ci).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert!(!out.stdout.contains("# group"), "{}", out.stdout);
    }
    // CI unnamed: G's repository layer, `a` without a group.
    let out = run(&g, &show, &home, &ci).await;
    assert_ne!(out.code, 0, "{}", out.stdout);
    let refused = ".pin-toolkit.toml: `trusted-registries` is not allowed in a repository config";
    assert!(out.stderr.contains(refused), "{}", out.stderr);
    let out = run(&a, &show, &home, &ci).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stdout.contains("# group"), "{}", out.stdout);

    // S27: G listed, its local path is a group entry (T35c); in the
    // gated file of the loose `G/l` it is `l`'s config error only.
    let local = "[plugins.gitlab-ci.sources]\n\"x/y\" = \"../../.config/glab-cli\"\n";
    write(&g, ".pin-toolkit.toml", &format!("{}{local}", style("off")));
    for cwd in [&g, &a] {
        let out = run(cwd, &show, &home, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert!(out.stdout.contains(off), "{}", out.stdout);
    }
    let l = g.join("l");
    write(&l, ".pin-toolkit.toml", &format!("{}{local}", style("off")));
    write(&l, ".gitlab-ci.yml", "image: alpine:3.19\n");
    let out = run(&l, &[], &home, &[]).await;
    let s27 = ".pin-toolkit.toml: plugins.gitlab-ci.sources.\"x/y\": local paths in \
               [plugins.gitlab-ci.sources] are allowed only";
    assert!(out.stderr.contains(s27), "{}", out.stderr);
    assert_eq!(
        out.stderr.matches("local paths in").count(),
        1,
        "{}",
        out.stderr
    );

    // D592: a URL in G's file is a group entry for G (listed, T35c) and
    // `a`; in `l`'s file it is `l`'s repository entry.
    let url = "[plugins.gitlab-ci.sources]\n\"x/y\" = \"https://gitlab.example.com/x/y\"\n";
    write(&g, ".pin-toolkit.toml", &format!("{}{url}", style("off")));
    write(&l, ".pin-toolkit.toml", &format!("{}{url}", style("off")));
    let entry = "plugins.gitlab-ci.sources.\"x/y\" = \"https://gitlab.example.com/x/y\"";
    for (cwd, label) in [(&g, "group"), (&a, "group"), (&l, "repo")] {
        let out = run(cwd, &show, &home, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let want = format!("{entry}  # {label}\n");
        assert!(out.stdout.contains(&want), "{want}\n{}", out.stdout);
    }
}

/// D595: an explicit path argument
/// through a symbolic link to a parent folder (`link -> real`) into a
/// loose project whose root file the user owns still reads that file —
/// the root is canonicalised once and its file opened beneath it, no
/// `is a symbolic link` refusal; the same for a trusted loose group root.
#[cfg(unix)]
#[tokio::test]
async fn loose_root_through_symlinked_parent() {
    let (dir, home) = home_tree("loose-symlinked-parent");
    global_toml(&home, TRUSTED);
    let real = dir.join("real");
    write(&real, "x/.pin-toolkit.toml", &style("off"));
    write(&real, "x/.gitlab-ci.yml", "image: alpine:3.19\n");
    std::os::unix::fs::symlink(&real, dir.join("link")).unwrap();
    let g = home.join("projects");
    write(&g, "y/.pin-toolkit.toml", &style("off"));
    write(&g, "y/.gitlab-ci.yml", "image: node:20\n");
    std::os::unix::fs::symlink(&g, dir.join("glink")).unwrap();

    // From `$HOME`, which does not hold them: each file's parent is its
    // loose root (D161).
    for (arg, root, image) in [
        (
            dir.join("link/x/.gitlab-ci.yml"),
            real.join("x"),
            "alpine:3.19",
        ),
        (dir.join("glink/y/.gitlab-ci.yml"), g.join("y"), "node:20"),
    ] {
        let arg = arg.display().to_string();
        let out = run(&home, &[&arg], &home, &[]).await;
        assert_eq!(out.code, 0, "{arg}: {}", out.stderr);
        assert!(!out.stderr.contains("symbolic link"), "{}", out.stderr);
        assert_eq!(
            ci_file(&root),
            format!("image: {image}\n"),
            "{}",
            out.stderr
        );
    }
}

/// PT-G9 (D528; P §6.1, §10.2, D233): an untrusted group G above the
/// repositories `a` and `b` is not applied, with exactly one trust
/// warning naming G's file and the global config; at `-v` with G trusted
/// the project note names the group file.
#[tokio::test]
async fn untrusted_group_ignored() {
    let (_dir, home) = home_tree("untrusted-group");
    let global = global_toml(&home, "version = 1\n");
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", &style("off"));
    let a = repo_at(&g.join("a"), "alpine:3.19");
    let b = repo_at(&g.join("b"), "node:20");

    let out = run(&home, &["projects"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let pinned = |image: &str| format!("image: {image}@{DIGEST}\n");
    assert_eq!(ci_file(&a), pinned("alpine:3.19"), "{}", out.stderr);
    assert_eq!(ci_file(&b), pinned("node:20"), "{}", out.stderr);
    let want = format!(
        "pin-toolkit: warning: projects/.pin-toolkit.toml: group config ignored: \
         projects is not in trusted-groups ({})\n",
        global.display()
    );
    assert!(out.stderr.contains(&want), "{want}{}", out.stderr);
    let lines = out.stderr.matches("group config ignored").count();
    assert_eq!(lines, 1, "{}", out.stderr);

    global_toml(&home, TRUSTED);
    let out = run(&a, &["-v", "--check"], &home, &[]).await;
    let note = "pin-toolkit: note: project .: group ../.pin-toolkit.toml; repo none\n";
    assert!(out.stderr.contains(note), "{}", out.stderr);

    // In CI, named but no opt-in: a note at `-v`, once.
    let named = global.display().to_string();
    let argv = ["-v", "--check", "--global-config", &named];
    let out = run(&g, &argv, &home, &[("CI", "true")]).await;
    let note = "pin-toolkit: note: .pin-toolkit.toml: group config ignored in CI (it needs \
                group-config-in-ci and a global config named with --global-config whose \
                trusted-groups lists its folder)\n";
    assert_eq!(out.stderr.matches(note).count(), 1, "{}", out.stderr);
    assert!(!out.stderr.contains("warning: "), "{}", out.stderr);
}

/// D529, D537 (P §5.6, D167): a project's JSON `group_files` lists the group
/// files applied to it, outermost first, shown from the cwd; under
/// `--config` no group file is read, so the list is empty.
#[tokio::test]
async fn json_group_files() {
    let (_dir, home) = home_tree("json-group-files");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", &style("off"));
    let a = repo_at(&g.join("a"), "alpine:3.19");

    let out = run(&a, &["--json", "--dry-run"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
    let want = serde_json::json!(["../.pin-toolkit.toml"]);
    assert_eq!(v["projects"][0]["group_files"], want, "{v}");

    write(&a, "alt.toml", &style("digest"));
    let argv = ["--json", "--dry-run", "--config", "alt.toml"];
    let out = run(&a, &argv, &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(
        v["projects"][0]["group_files"],
        serde_json::json!([]),
        "{v}"
    );
}

/// D530 (P §6.1, PD46): `config check FILE` parses a file in a group folder
/// (trusted, below `$HOME`, no `.git` on the way) with the group schema, so
/// `trusted-registries` is a key of it; the same file in an untrusted folder
/// is a repository file and the trust refusal names the key.
#[tokio::test]
async fn config_check_group_file() {
    let (_dir, home) = home_tree("config-check-group");
    global_toml(&home, TRUSTED);
    let text = "version = 1\ntrusted-registries = [\"r.example/x\"]\n";
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", text);
    let out = run(&g, &["config", "check", ".pin-toolkit.toml"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);

    let u = home.join("other");
    write(&u, ".pin-toolkit.toml", text);
    let out = run(&u, &["config", "check", ".pin-toolkit.toml"], &home, &[]).await;
    assert_eq!(out.code, 2, "{}", out.stdout);
    assert!(
        out.stderr
            .contains("`trusted-registries` is not allowed in a repository config"),
        "{}",
        out.stderr
    );
}

/// D530, final review fp3: to tell a group file, `config check FILE` reads
/// the global config a run would read, so its errors exit 2 there too: a
/// relative `PIN_TOOLKIT_GLOBAL_CONFIG` (the value not echoed) and a named
/// file that is missing. `config check --global` reads no global config,
/// so the variable does not matter to it.
#[tokio::test]
async fn config_check_reads_the_run_global() {
    let (_dir, home) = home_tree("config-check-run-global");
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", "version = 1\n");
    write(&g, "pin-global.toml", "version = 1\n");
    let check = ["config", "check", ".pin-toolkit.toml"];
    let named = [("PIN_TOOLKIT_GLOBAL_CONFIG", "pin-global.toml")];
    let out = run(&g, &check, &home, &named).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    let want = "pin-toolkit: PIN_TOOLKIT_GLOBAL_CONFIG: expected an absolute path\n";
    assert_eq!(out.stderr, want);

    let missing = [
        "--global-config",
        "missing.toml",
        "config",
        "check",
        ".pin-toolkit.toml",
    ];
    let out = run(&g, &missing, &home, &[]).await;
    assert_eq!((out.code, out.stdout.as_str()), (2, ""), "{}", out.stderr);
    assert!(
        (out.stderr).contains("config file not found: missing.toml"),
        "{}",
        out.stderr
    );

    let global = ["config", "check", "--global", "pin-global.toml"];
    let out = run(&g, &global, &home, &named).await;
    assert_eq!(
        (out.code, out.stdout.as_str(), out.stderr.as_str()),
        (0, "pin-global.toml: ok\n", "")
    );
}

/// D536, F2 (P §6.1): `config check --global` checks the form of the
/// `trusted-groups` entries only: it never resolves them against `HOME`,
/// which here does not exist.
#[tokio::test]
async fn config_check_global_form_only() {
    let (_dir, home) = home_tree("config-check-form");
    let absent = home.join("homeless-shelter");
    write(
        &home,
        "ok.toml",
        "version = 1\ntrusted-groups = [\"~/work\", \"/home/u/projects\"]\n",
    );
    let out = run(
        &home,
        &["config", "check", "--global", "ok.toml"],
        &absent,
        &[],
    )
    .await;
    assert_eq!(out.code, 0, "{}", out.stderr);

    write(
        &home,
        "bad.toml",
        "version = 1\ntrusted-groups = [\"relative/x\"]\n",
    );
    let out = run(
        &home,
        &["config", "check", "--global", "bad.toml"],
        &absent,
        &[],
    )
    .await;
    assert_eq!(out.code, 2, "{}", out.stdout);
    assert!(
        out.stderr
            .contains("trusted-groups[0] must be a folder below $HOME"),
        "{}",
        out.stderr
    );
}

/// PT-G2 (D517; P §6.2): in nested trusted groups H and H/G the inner
/// file wins where they disagree, and its `[pin]` beats the outer
/// group's rule for third-party images (one rank per group layer).
#[tokio::test]
async fn inner_group_wins() {
    let (_dir, home) = home_tree("inner-group-wins");
    global_toml(&home, NESTED);
    let h = home.join("projects");
    let g = h.join("g");
    let rule = "[[pin.rules]]\nwhose = \"third-party\"\nstyle = \"off\"\n";
    write(&h, ".pin-toolkit.toml", &format!("{}{rule}", style("off")));
    write(&g, ".pin-toolkit.toml", &style("digest"));
    let a = repo_at(&g.join("a"), "alpine:3.19");

    let out = run(&a, &["config", "show", "--origin"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let s = &out.stdout;
    assert!(s.contains("pin.style = \"digest\"  # group\n"), "{s}");
    let files = "# config.group-files = [\"../../.pin-toolkit.toml\", \"../.pin-toolkit.toml\"]";
    assert!(s.contains(files), "{s}");

    // The outer rule is one more specific than the inner `[pin] style`,
    // and still loses: the third-party image is pinned.
    let out = run(&h, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        ci_file(&a),
        format!("image: alpine:3.19@{DIGEST}\n"),
        "{}",
        out.stderr
    );
}

/// PT-G8 (P §6.1 condition 3): a repository's folder is no group folder,
/// for the repositories inside it too: `Q` (`.git` directory, own file),
/// its submodule `Q/m` (`.git` file) and `Q/sub/n` below a folder `Q/sub`
/// with a file. Neither `Q`'s nor `Q/sub`'s file is a group file of `m` or
/// `n`; the trusted `G` above `Q` applies to both.
#[tokio::test]
async fn repo_dirs_are_not_groups() {
    let (_dir, home) = home_tree("repo-dirs-not-groups");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    write(&g, ".pin-toolkit.toml", &style("off"));
    let q = repo_at(&g.join("q"), "alpine:3.19");
    write(&q, ".pin-toolkit.toml", &style("digest"));
    let m = q.join("m");
    write(&m, ".git", "gitdir: ../.git/modules/m\n");
    write(&m, ".gitlab-ci.yml", "image: node:20\n");
    write(&q, "sub/.pin-toolkit.toml", &style("digest"));
    let n = repo_at(&q.join("sub/n"), "node:20");

    for (cwd, files) in [
        (&m, "[\"../../.pin-toolkit.toml\"]"),
        (&n, "[\"../../../.pin-toolkit.toml\"]"),
        (&q, "[\"../.pin-toolkit.toml\"]"),
    ] {
        let out = run(cwd, &["config", "show", "--origin"], &home, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        let s = &out.stdout;
        let want = format!("# config.group-files = {files}  # group\n");
        assert!(s.contains(&want), "{want}{s}");
        let (own, group) = (
            "pin.style = \"digest\"  # repo",
            "pin.style = \"off\"  # group",
        );
        // `Q` has its own file; `m` and `n` only the group's.
        assert_eq!(s.contains(own), cwd == &q, "{s}");
        assert_eq!(s.contains(group), cwd != &q, "{s}");
    }
}

/// PT-G3 (P §6.1 conditions 2 and 6, D538): a group folder outside `$HOME`
/// is never a group. Listed in `trusted-groups` it is the global config's
/// error (exit 2); unlisted, its file is ignored without a word; with
/// `HOME=/` any entry is that error.
#[tokio::test]
async fn outside_home_ignored() {
    let (dir, home) = home_tree("outside-home");
    let outside = dir.join("outside");
    write(&outside, ".pin-toolkit.toml", &style("off"));
    let a = repo_at(&outside.join("a"), "alpine:3.19");
    global_toml(&home, TRUSTED);
    let show = ["config", "show", "--origin"];

    // Not listed: ignored silently, `$HOME`'s group list is empty.
    let out = run(&a, &show, &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(out.stderr, "", "{}", out.stderr);
    assert!(
        out.stdout.contains("# config.group-files = []"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("# group"), "{}", out.stdout);
    // A run too: no "group config ignored" warning, the file is no group's.
    let out = run(&a, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stderr.contains("ignored"), "{}", out.stderr);
    assert!(!out.stderr.contains("warning"), "{}", out.stderr);
    assert_eq!(ci_file(&a), format!("image: alpine:3.19@{DIGEST}\n"));

    // Listed: the global config's error, naming it.
    let entry = outside.display().to_string();
    let listed = format!("version = 1\ntrusted-groups = [\"{entry}\"]\n");
    global_toml(&home, &listed);
    let out = run(&a, &show, &home, &[]).await;
    assert_eq!(out.code, 2, "{}", out.stdout);
    // D599: the entry is named by its index, its value is not echoed.
    let want = "config.toml: trusted-groups[0] must be a folder below $HOME";
    assert!(out.stderr.contains(want), "{want}\n{}", out.stderr);
    assert!(!out.stderr.contains(&entry), "{}", out.stderr);

    // `HOME=/`: no folder is below it (D538).
    global_toml(&home, TRUSTED);
    let out = run(&a, &show, &home, &[("HOME", "/")]).await;
    assert_eq!(out.code, 2, "{}", out.stdout);
    let want = "trusted-groups[0] must be a folder below $HOME";
    assert!(out.stderr.contains(want), "{}", out.stderr);
    assert!(!out.stderr.contains("~/projects"), "{}", out.stderr);
}

/// The current user owns everything but a `.pin-toolkit.toml`, which
/// another user does (review L13: the repositories' `.git` stay trusted).
fn foreign_files(path: &Path) -> Owner {
    match path.file_name().and_then(|n| n.to_str()) {
        Some(".pin-toolkit.toml") => Owner::Other,
        _ => Owner::CurrentUser,
    }
}

/// PT-G4 (P §6.4, D520, D542; §L L1): a group file the user does not own,
/// a symbolic link or no regular file (a FIFO, no hang) is the config
/// error of every project below its folder, naming the file: exit 2, not
/// ignored, no trust warning.
#[tokio::test]
async fn owner_check_files() {
    let (_dir, home) = home_tree("owner-check-files");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    let group_file = write_group(&g);
    let a = repo_at(&g.join("a"), "alpine:3.19");
    let b = repo_at(&g.join("b"), "node:20");

    // Not owned: each project's error entry names the file.
    let argv = ["--json", "--dry-run"];
    let out = run_owned(&g, &argv, &home, &[], Some(foreign_files)).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
    let roots: Vec<_> = (v["projects"].as_array().unwrap().iter())
        .map(|p| p["root"].as_str().unwrap())
        .collect();
    assert_eq!(roots, [".", "a", "b"], "{v}");
    // One error entry per project below G (G itself is a loose project).
    let errors = v["plugins"]["gitlab-ci"]["errors"].as_array().unwrap();
    assert_eq!(errors.len(), roots.len(), "{v}");
    for e in errors {
        assert_eq!(e["file"], ".pin-toolkit.toml", "{v}");
        let message = e["message"].as_str().unwrap();
        assert!(message.starts_with("not owned by you or root"), "{v}");
    }
    assert!(
        !out.stderr.contains("group config ignored"),
        "{}",
        out.stderr
    );
    assert!(!out.stderr.contains("warning: "), "{}", out.stderr);
    for (root, image) in [(&a, "alpine:3.19"), (&b, "node:20")] {
        assert_eq!(ci_file(root), format!("image: {image}\n"));
    }
    // A single project: the error is the file's.
    let out = run_owned(&b, &[], &home, &[], Some(foreign_files)).await;
    assert_eq!(out.code, 2, "{}", out.stderr);
    let want = "pin-toolkit: ../.pin-toolkit.toml: not owned by you or root \
                (a group config file must be; fix its owner or remove the folder \
                from trusted-groups)";
    assert!(out.stderr.contains(want), "{}", out.stderr);
    // T22a (L1, D596): `--config` would drop every group file, no hint.
    assert!(!out.stderr.contains("--config"), "{}", out.stderr);
    for e in errors {
        let message = e["message"].as_str().unwrap();
        assert!(message.contains("fix its owner or remove"), "{v}");
        assert!(!message.contains("--config"), "{v}");
    }

    // A symbolic link, even to a file the user owns.
    #[cfg(unix)]
    {
        std::fs::remove_file(&group_file).unwrap();
        write(&home, "real.toml", &style("off"));
        std::os::unix::fs::symlink(home.join("real.toml"), &group_file).unwrap();
        let out = run(&b, &[], &home, &[]).await;
        assert_eq!(out.code, 2, "{}", out.stderr);
        let want = "pin-toolkit: ../.pin-toolkit.toml: is a symbolic link";
        assert!(out.stderr.contains(want), "{}", out.stderr);
        assert_eq!(ci_file(&b), "image: node:20\n");
    }

    // A FIFO: refused before it is opened, so nothing blocks.
    #[cfg(unix)]
    {
        use rustix::fs::{CWD, FileType, Mode, mknodat};
        std::fs::remove_file(&group_file).unwrap();
        mknodat(
            CWD,
            &group_file,
            FileType::Fifo,
            Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();
        let run = run(&b, &[], &home, &[]);
        let out = tokio::time::timeout(std::time::Duration::from_secs(60), run)
            .await
            .expect("a FIFO group file must not block the run");
        assert_eq!(out.code, 2, "{}", out.stderr);
        let want = "pin-toolkit: ../.pin-toolkit.toml: not a regular file";
        assert!(out.stderr.contains(want), "{}", out.stderr);
    }
}

/// G's group file (`pin.style = "off"`), returned.
fn write_group(g: &Path) -> PathBuf {
    write(g, ".pin-toolkit.toml", &style("off"));
    g.join(".pin-toolkit.toml")
}

/// A group file with global-only `hosts` (PT-G5), a trust key and
/// `send-followed-text` / `trusted-groups` (PT-G14), each alone.
const GLOBAL_ONLY: [(&str, &str); 3] = [
    ("hosts", "[hosts.\"g.example\"]\nkind = \"gitlab\"\n"),
    ("send-followed-text", "send-followed-text = true\n"),
    ("trusted-groups", "trusted-groups = [\"~/other\"]\n"),
];

/// PT-G5 (P §6.3, D524): a group file with a global-only key (`[hosts]`,
/// `send-followed-text`, `trusted-groups`) is a config error naming the
/// key and the layer, for every project below its folder.
#[tokio::test]
async fn group_rejects_global_only() {
    let (_dir, home) = home_tree("group-rejects-global-only");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    repo_at(&g.join("a"), "alpine:3.19");
    repo_at(&g.join("b"), "node:20");
    for (key, text) in GLOBAL_ONLY {
        write(&g, ".pin-toolkit.toml", &format!("version = 1\n{text}"));
        let want = format!("`{key}` is a global-only key; it is not allowed in a group config");

        let out = run(&g, &["--json", "--dry-run"], &home, &[]).await;
        assert_eq!(out.code, 2, "{key}: {}", out.stderr);
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        let roots = v["projects"].as_array().unwrap().len();
        let errors = v["plugins"]["gitlab-ci"]["errors"].as_array().unwrap();
        assert_eq!(errors.len(), roots, "{key}: {v}");
        assert_eq!(roots, 3, "{key}: G, a and b: {v}");
        for e in errors {
            assert_eq!(e["file"], ".pin-toolkit.toml", "{key}: {v}");
            assert_eq!(e["message"], want.as_str(), "{key}: {v}");
        }
        // From below: the file is named as the repository sees it.
        let out = run(&g.join("b"), &[], &home, &[]).await;
        assert_eq!(out.code, 2, "{key}: {}", out.stderr);
        let line = format!("pin-toolkit: ../.pin-toolkit.toml: {want}");
        assert!(out.stderr.contains(&line), "{line}\n{}", out.stderr);
        assert_eq!(ci_file(&g.join("b")), "image: node:20\n");
    }
}

/// PT-G14 (D524, D593; P §6.3): a group file may hold `trusted-registries`
/// and `trust-gitlab-registry`: applied, shown as `# group`; a repository
/// file may not. The other trust-class keys stay global (PT-G5).
#[tokio::test]
async fn group_trust_keys() {
    let (_dir, home) = home_tree("group-trust-keys");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    let text =
        "version = 1\ntrusted-registries = [\"r.example/x\"]\ntrust-gitlab-registry = true\n";
    write(&g, ".pin-toolkit.toml", text);
    let a = repo_at(&g.join("a"), "alpine:3.19");

    let out = run(&a, &["config", "show", "--origin"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let s = &out.stdout;
    assert!(
        s.contains("trusted-registries = [\"r.example/x\"]  # group\n"),
        "{s}"
    );
    assert!(s.contains("trust-gitlab-registry = true  # group\n"), "{s}");

    // In a repository file each of the keys is the repository's error.
    for key in ["trusted-registries", "trust-gitlab-registry"] {
        let line = text.lines().find(|l| l.starts_with(key)).unwrap();
        write(&a, ".pin-toolkit.toml", &format!("version = 1\n{line}\n"));
        let out = run(&a, &["config", "show", "--origin"], &home, &[]).await;
        assert_eq!(out.code, 2, "{key}: {}", out.stdout);
        let want = format!("`{key}` is not allowed in a repository config");
        assert!(out.stderr.contains(&want), "{want}\n{}", out.stderr);
    }
}

/// A trusted `G` whose group file has `body` and the repository `G/a`
/// including `teama/ci-lib` (a `$SHARED_TAG` to follow), with the host
/// `gitlab.example.com` enabled and `gitlab.other.example` its primary.
fn sources_scene(name: &str, body: &str) -> (Scratch, PathBuf, PathBuf) {
    let (dir, home) = home_tree(name);
    let hosts = "[hosts.\"gitlab.example.com\"]\nkind = \"gitlab\"\nremote-reads = true\n";
    global_toml(&home, &format!("{TRUSTED}{hosts}"));
    let g = home.join("projects");
    let hosts = "[plugins.gitlab-ci]\ngitlab-hosts = [\"gitlab.example.com\"]\n";
    write(
        &g,
        ".pin-toolkit.toml",
        &format!("version = 1\n{hosts}{body}"),
    );
    let a = g.join("a");
    std::fs::create_dir_all(a.join(".git")).unwrap();
    let ci = "include:\n  - project: teama/ci-lib\n    ref: v1.0\n    file: templates/lib.yml\n\
              app:\n  image: registry.example.com/teama/app:$SHARED_TAG\n";
    write(&a, ".gitlab-ci.yml", ci);
    support::origin(&a, "https://gitlab.other.example/group/app.git");
    (dir, home, a)
}

/// The primary host of [`sources_scene`].
const PRIMARY: [(&str, &str); 1] = [("PIN_TOOLKIT_GITLAB_HOST", "gitlab.other.example")];

/// T3c (D591–D593, D472; V1e-1b §N (3)/(4)): a trusted group's
/// `[plugins.gitlab-ci.sources]` entries are group entries: a URL one is
/// passed over by `api-sources = false` with a note, and a local path
/// (allowed in the trusted slot) that is no checkout with a warning (D650),
/// each naming the layer `group config`, never the path; `config show
/// --origin` says `# group`;
/// a repository's entry for the same project keeps the repository slot.
#[tokio::test]
async fn group_sources_entries() {
    let url = "https://gitlab.example.com/teama/ci-lib";
    let table = "[plugins.gitlab-ci.sources]\n";
    let (_dir, home, a) = sources_scene(
        "group-sources-url",
        &format!("{table}\"teama/ci-lib\" = \"{url}\"\n"),
    );
    let note = |layer: &str, why: &str| {
        format!(
            "pin-toolkit: note: sources entry teama/ci-lib ({layer} config) is not used ({why})"
        )
    };
    let out = run(&a, &["-v", "--check"], &home, &PRIMARY).await;
    let want = note("group", "api-sources = false");
    assert!(out.stderr.contains(&want), "{want}\n{}", out.stderr);
    let out = run(&a, &["config", "show", "--origin"], &home, &PRIMARY).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let entry = format!("plugins.gitlab-ci.sources.\"teama/ci-lib\" = \"{url}\"  # group\n");
    assert!(out.stdout.contains(&entry), "{entry}{}", out.stdout);

    // D472: the repository's entry for the same project keeps its slot.
    let own = "version = 1\n[plugins.gitlab-ci.sources]\n\"teama/ci-lib\" = \"https://gitlab.example.com/teama/own\"\n";
    write(&a, ".pin-toolkit.toml", own);
    let out = run(&a, &["-v", "--check"], &home, &PRIMARY).await;
    let want = note("repository", "api-sources = false");
    assert!(out.stderr.contains(&want), "{want}\n{}", out.stderr);
    assert!(!out.stderr.contains("(group config)"), "{}", out.stderr);

    // A local path: passed over, its text nowhere in the run's output.
    let local = "/glpat-canary-dir/glab-cli";
    let body = format!("{table}\"teama/ci-lib\" = \"{local}\"\n");
    let (_dir, home, a) = sources_scene("group-sources-local", &body);
    let out = run(&a, &["-v", "--check"], &home, &PRIMARY).await;
    assert_ne!(out.code, 2, "{}", out.stderr);
    let want = "pin-toolkit: warning: sources entry teama/ci-lib (group config): \
                not a checkout of teama/ci-lib";
    assert!(out.stderr.contains(want), "{want}\n{}", out.stderr);
    for text in [&out.stdout, &out.stderr] {
        assert!(!text.contains("canary"), "{text}");
        assert!(!text.contains("glab-cli"), "{text}");
    }
    let out = run(
        &a,
        &["--api-sources", "--api-includes", "-v", "--check"],
        &home,
        &PRIMARY,
    )
    .await;
    for text in [&out.stdout, &out.stderr] {
        assert!(!text.contains("canary"), "{text}");
    }
}

/// The `config show --origin` lines of `out` holding any of `needles`.
fn lines_of(out: &Output, needles: &[&str]) -> Vec<String> {
    let has = |l: &&str| needles.iter().any(|n| l.contains(n));
    out.stdout.lines().filter(has).map(str::to_string).collect()
}

/// PT-G6 (P §6.1, D537): `--no-config` reads no group file (nor the
/// global config, which may be missing, nor the repository's); a named
/// repository file (`--config F`, `PIN_TOOLKIT_CONFIG=F`) replaces group
/// and repository files, so no group file is read; `--global-config G`
/// names the global config whose `trusted-groups` then count.
#[tokio::test]
async fn no_config_and_config_flag() {
    let (_dir, home) = home_tree("no-config-and-config");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    let body = "[plugins.gitlab-ci]\nfollow = false\n";
    write(&g, ".pin-toolkit.toml", &format!("{}{body}", style("off")));
    let a = repo_at(&g.join("a"), "alpine:3.19");
    write(&a, ".pin-toolkit.toml", &style("off"));
    write(&home, "f.toml", &style("digest"));
    let f = home.join("f.toml").display().to_string();
    let show = ["config", "show", "--origin"];
    let probe = ["# config.", "pin.style", "gitlab-ci.follow"];
    let with = |flags: &[&str]| -> Vec<String> {
        let mut argv = show.to_vec();
        argv.extend_from_slice(flags);
        argv.iter().map(|s| s.to_string()).collect()
    };
    let go = |flags: Vec<String>, extra: Vec<(&'static str, String)>| {
        let (a, home) = (a.clone(), home.clone());
        async move {
            let argv: Vec<&str> = flags.iter().map(String::as_str).collect();
            let vars: Vec<(&str, &str)> = extra.iter().map(|(k, v)| (*k, v.as_str())).collect();
            run(&a, &argv, &home, &vars).await
        }
    };

    // The control: the group's file applies.
    let out = go(with(&[]), vec![]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let files = lines_of(&out, &["# config.group-files"]);
    assert_eq!(
        files,
        ["# config.group-files = [\"../.pin-toolkit.toml\"]  # group"]
    );

    // `--no-config`: no group layer, no global, no repository file.
    let out = go(with(&["--no-config"]), vec![]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let l = lines_of(&out, &probe);
    assert!(
        l.contains(&"# config.global-file = \"none\"  # --no-config".into()),
        "{l:?}"
    );
    assert!(
        l.contains(&"# config.group-files = []  # default".into()),
        "{l:?}"
    );
    assert!(!out.stdout.contains("# group"), "{}", out.stdout);
    assert!(
        l.contains(&"plugins.gitlab-ci.follow = true  # default".into()),
        "{l:?}"
    );

    // With a missing global named, nothing is read: no error either.
    let missing = home.join("missing.toml").display().to_string();
    let out = go(with(&["--no-config", "--global-config", &missing]), vec![]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(out.stderr, "");
    let l = lines_of(&out, &probe);
    assert!(
        l.contains(&"# config.global-file = \"none\"  # --no-config".into()),
        "{l:?}"
    );
    assert!(
        l.contains(&"# config.group-files = []  # default".into()),
        "{l:?}"
    );

    // `--config F` and `PIN_TOOLKIT_CONFIG=F` replace the group and the
    // repository files; the group's `follow = false` is not read.
    let named = go(with(&["--config", &f]), vec![]).await;
    let env = go(with(&[]), vec![("PIN_TOOLKIT_CONFIG", f.clone())]).await;
    for (how, out) in [("--config", named), ("PIN_TOOLKIT_CONFIG", env)] {
        assert_eq!(out.code, 0, "{how}: {}", out.stderr);
        let l = lines_of(&out, &probe);
        assert!(
            l.contains(&"# config.group-files = []  # default".into()),
            "{how}: {l:?}"
        );
        assert!(
            l.contains(&"pin.style = \"digest\"  # repo".into()),
            "{how}: {l:?}"
        );
        assert!(
            l.contains(&"plugins.gitlab-ci.follow = true  # default".into()),
            "{how}: {l:?}"
        );
        assert!(!out.stdout.contains("# group"), "{how}: {}", out.stdout);
    }

    // `--global-config G`: the named global's `trusted-groups` count.
    global_toml(&home, "version = 1\n");
    let out = go(with(&[]), vec![]).await;
    assert!(
        out.stdout.contains("# config.group-files = []"),
        "{}",
        out.stdout
    );
    write(&home, "gl.toml", TRUSTED);
    let named = home.join("gl.toml").display().to_string();
    let out = go(with(&["--global-config", &named]), vec![]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let files = lines_of(&out, &["# config.group-files"]);
    assert_eq!(
        files,
        ["# config.group-files = [\"../.pin-toolkit.toml\"]  # group"]
    );
}

/// PT-G7 (P §5.6, D167, D263): `config show --origin` in a project below
/// nested trusted groups labels the group values `# group` and lists the
/// group files, outermost first, in `config.group-files`; without
/// `--origin` the list is there, the labels are not.
#[tokio::test]
async fn config_show_group_origin() {
    let (_dir, home) = home_tree("show-group-origin");
    global_toml(&home, NESTED);
    let h = home.join("projects");
    let g = h.join("g");
    let body = "[plugins.gitlab-ci]\nfollow = false\n";
    write(&h, ".pin-toolkit.toml", &format!("{}{body}", style("off")));
    write(&g, ".pin-toolkit.toml", &style("digest"));
    let a = repo_at(&g.join("a"), "alpine:3.19");
    write(
        &a,
        ".pin-toolkit.toml",
        "version = 1\n[plugins.gitlab-ci]\napi-includes = true\n",
    );

    let out = run(&a, &["config", "show", "--origin"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let l = lines_of(&out, &["# group", "# repo", "# config.group"]);
    let files =
        "# config.group-files = [\"../../.pin-toolkit.toml\", \"../.pin-toolkit.toml\"]  # group";
    let want = [
        "# config.repo-file = \".pin-toolkit.toml\"  # repo",
        files,
        "pin.style = \"digest\"  # group",
        "plugins.gitlab-ci.follow = false  # group",
        "plugins.gitlab-ci.api-includes = true  # repo",
    ];
    let order = |l: &str| want.iter().position(|w| *w == l);
    let mut got: Vec<_> = l.iter().filter_map(|l| order(l)).collect();
    got.sort_unstable();
    got.dedup();
    assert_eq!(got.len(), want.len(), "{l:#?}");
    let out = run(&a, &["config", "show"], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    let files = "# config.group-files = [\"../../.pin-toolkit.toml\", \"../.pin-toolkit.toml\"]\n";
    assert!(out.stdout.contains(files), "{}", out.stdout);
    assert!(!out.stdout.contains("# group"), "{}", out.stdout);
}

/// A CI file with two jobs: `alpine:3.19` and `node:20`.
const TWO_IMAGES: &str = "a:\n  image: alpine:3.19\nn:\n  image: node:20\n";

/// A group file (G) with a `[plugins.gitlab-ci]` body.
fn gitlab_ci(body: &str) -> String {
    format!("version = 1\n[plugins.gitlab-ci]\n{body}")
}

/// PT-G12 (D515; P §6.2): a nearer file's list replaces the farther
/// file's: a group's `ignore` and `image-paths` give way to a
/// repository's, and the command line's `--image-path` adds to either.
#[tokio::test]
async fn nearer_list_replaces() {
    let (_dir, home) = home_tree("nearer-list-replaces");
    global_toml(&home, TRUSTED);
    let g = home.join("projects");
    let a = g.join("a");
    let (alpine, node) = ("alpine:3.19", "node:20");
    let (pinned_alpine, pinned_node) = (format!("{alpine}@{DIGEST}"), format!("{node}@{DIGEST}"));
    let ci = |alpine: &str, node: &str| format!("a:\n  image: {alpine}\nn:\n  image: {node}\n");
    let reset = || write(&a, ".gitlab-ci.yml", TWO_IMAGES);
    std::fs::create_dir_all(a.join(".git")).unwrap();
    write(
        &g,
        ".pin-toolkit.toml",
        &gitlab_ci("ignore = [\"alpine*\"]\n"),
    );

    // The group's list alone: alpine is left alone, node pinned.
    reset();
    let out = run(&a, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(ci_file(&a), ci(alpine, &pinned_node), "{}", out.stderr);

    // The repository's empty list replaces it: alpine is pinned.
    write(&a, ".pin-toolkit.toml", &gitlab_ci("ignore = []\n"));
    reset();
    let out = run(&a, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        ci_file(&a),
        ci(&pinned_alpine, &pinned_node),
        "{}",
        out.stderr
    );

    // The repository's `node*` replaces it: node is left, alpine pinned.
    write(
        &a,
        ".pin-toolkit.toml",
        &gitlab_ci("ignore = [\"node*\"]\n"),
    );
    reset();
    let out = run(&a, &[], &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(ci_file(&a), ci(&pinned_alpine, node), "{}", out.stderr);

    // `image-paths`: the repository's list replaces the group's; the
    // flag adds to whichever file's list.
    let doc = "spec:\n  inputs:\n    image:\n      default: alpine:3.19\n    tool:\n      default: node:20\n---\njob:\n  script: [\"true\"]\n";
    let spec = |image: &str, tool: &str| {
        format!(
            "spec:\n  inputs:\n    image:\n      default: {image}\n    tool:\n      default: {tool}\n---\njob:\n  script: [\"true\"]\n"
        )
    };
    let (image, tool) = ("spec.inputs.image.default", "spec.inputs.tool.default");
    write(
        &g,
        ".pin-toolkit.toml",
        &gitlab_ci(&format!("image-paths = [\"{image}\"]\n")),
    );
    let start = || {
        write(&a, ".gitlab-ci.yml", doc);
        write(&a, ".pin-toolkit.toml", "version = 1\n");
    };
    let go = |argv: Vec<&'static str>| {
        let (a, home) = (a.clone(), home.clone());
        async move { run(&a, &argv, &home, &[]).await }
    };
    // The group's list reaches a repository without one.
    start();
    let out = go(vec![]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(ci_file(&a), spec(&pinned_alpine, node), "{}", out.stderr);
    // The repository's list replaces the group's.
    start();
    write(
        &a,
        ".pin-toolkit.toml",
        &gitlab_ci(&format!("image-paths = [\"{tool}\"]\n")),
    );
    let out = go(vec![]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(ci_file(&a), spec(alpine, &pinned_node), "{}", out.stderr);
    // The flag adds to the repository's list, and to the group's.
    start();
    write(
        &a,
        ".pin-toolkit.toml",
        &gitlab_ci(&format!("image-paths = [\"{tool}\"]\n")),
    );
    let out = go(vec!["--image-path", image]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        ci_file(&a),
        spec(&pinned_alpine, &pinned_node),
        "{}",
        out.stderr
    );
    start();
    let out = go(vec!["--image-path", tool]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert_eq!(
        ci_file(&a),
        spec(&pinned_alpine, &pinned_node),
        "{}",
        out.stderr
    );
}

/// PG1 (P §6.1; D537): the group files of a git repository's project do
/// not depend on where the run starts: from the nested groups' folder, from
/// the repository or from a folder in it, `--json` lists the same files
/// (shown from the cwd), outermost first.
#[tokio::test]
async fn walk_start_irrelevant() {
    let (_dir, home) = home_tree("walk-start-irrelevant");
    global_toml(&home, NESTED);
    let h = home.join("projects");
    let g = h.join("g");
    write(&h, ".pin-toolkit.toml", &style("off"));
    write(&g, ".pin-toolkit.toml", &style("digest"));
    let a = repo_at(&g.join("a"), "alpine:3.19");
    write(&a, "sub/x.gitlab-ci.yml", "image: node:20\n");
    let a = a.canonicalize().unwrap();
    let want = [h.join(".pin-toolkit.toml"), g.join(".pin-toolkit.toml")];

    for cwd in [h.clone(), g.clone(), a.clone(), a.join("sub")] {
        let out = run(&cwd, &["--json", "--dry-run"], &home, &[]).await;
        assert_eq!(out.code, 0, "{}: {}", cwd.display(), out.stderr);
        let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
        let mine = |root: &serde_json::Value| cwd.join(root.as_str().unwrap()).canonicalize().ok();
        let project = (v["projects"].as_array().unwrap().iter())
            .find(|p| mine(&p["root"]) == Some(a.clone()))
            .unwrap_or_else(|| panic!("{}: {v}", cwd.display()));
        let files: Vec<PathBuf> = (project["group_files"].as_array().unwrap().iter())
            .map(|f| cwd.join(f.as_str().unwrap()).canonicalize().unwrap())
            .collect();
        let want: Vec<PathBuf> = want.iter().map(|f| f.canonicalize().unwrap()).collect();
        assert_eq!(files, want, "from {}: {v}", cwd.display());
    }
}
