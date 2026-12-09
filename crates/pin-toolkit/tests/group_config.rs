//! Group configs (P §6.1–§6.5, M-G): `.pin-toolkit.toml` files in trusted
//! folders between `$HOME` and a project, outside CI. The scratch home
//! comes from `support::home_tree`, the run's env from `support::home_env`.
//! The runs pin `.gitlab-ci.yml` files: the `gitlab-ci` plugin only.
#![cfg(feature = "gitlab-ci")]

mod support;

use std::path::{Path, PathBuf};

use pin_toolkit::Output;
use support::{global_toml, home_env, home_tree, run_group, write};
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A global config trusting `~/projects` (G).
const TRUSTED: &str = "version = 1\ntrusted-groups = [\"~/projects\"]\n";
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
    run_group(
        cwd,
        &all,
        &pairs,
        support::fakes(server.uri(), server.uri()),
    )
    .await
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
/// trust key is G's config error) and `a` runs without a group. A local
/// `sources` path in it is S27's config error for G only; `a` runs with
/// it as a group entry (noted, not read, D480).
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

    // S27: a local path is G's config error only.
    let local = "[plugins.gitlab-ci.sources]\n\"x/y\" = \"../../.config/glab-cli\"\n";
    write(&g, ".pin-toolkit.toml", &format!("{}{local}", style("off")));
    let out = run(&g, &[], &home, &[]).await;
    let s27 = ".pin-toolkit.toml: plugins.gitlab-ci.sources.\"x/y\": local paths in \
               [plugins.gitlab-ci.sources] are allowed only";
    assert!(out.stderr.contains(s27), "{}", out.stderr);
    assert_eq!(
        out.stderr.matches("local paths in").count(),
        1,
        "{}",
        out.stderr
    );
    let out = run(&a, &show, &home, &[]).await;
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains(off), "{}", out.stdout);

    // D592: a URL there is G's repository entry, `a`'s group entry.
    let url = "[plugins.gitlab-ci.sources]\n\"x/y\" = \"https://gitlab.example.com/x/y\"\n";
    write(&g, ".pin-toolkit.toml", &format!("{}{url}", style("off")));
    let entry = "plugins.gitlab-ci.sources.\"x/y\" = \"https://gitlab.example.com/x/y\"";
    for (cwd, label) in [(&g, "repo"), (&a, "group")] {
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
    global_toml(&home, TRUSTED);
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
