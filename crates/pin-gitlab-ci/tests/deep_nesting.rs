//! T29b (checkpoint H2, D545): hostile nesting is a value-free parse error,
//! never a stack overflow, on a 2 MiB thread (a tokio worker's stack).

use pin_core::plugin::Plugin;
use pin_gitlab_ci::GitlabCi;

/// `GitlabCi::external_ok` with the whole path budget left (D567).
fn external_ok(text: &str) -> Result<(), String> {
    let mut paths = pin_core::yaml::MAX_PATH_BYTES;
    GitlabCi.external_ok(text, &mut paths)
}

/// `f` on a fresh 2 MiB thread.
fn small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let t = std::thread::Builder::new().stack_size(2 << 20);
    t.spawn(f).unwrap().join().unwrap()
}

/// `n` nested block sequences around one scalar, on one line.
fn deep(n: usize) -> String {
    format!("{}glpat-secret", "- ".repeat(n))
}

#[test]
fn external_ok_deep_nesting_is_error() {
    // 40 KB: refused at the cap, naming the line, never the text.
    let err = small_stack(|| external_ok(&deep(20_000)));
    assert_eq!(err, Err("invalid YAML at line 1".into()));
    // At the cap every walker of the check (node count, anchors) runs.
    let at_cap = small_stack(|| external_ok(&deep(256)));
    assert_eq!(at_cap, Ok(()));
    // Anchors and aliases at the cap: the alias walk stays bounded.
    let aliased = format!("a: &a\n  {}x\nb: [*a, *a]\n", "- ".repeat(250));
    assert_eq!(small_stack(move || external_ok(&aliased)), Ok(()));
}

/// `n` hidden anchors, each nesting the one before in a sequence or a map:
/// `a<k>` is `k + 1` levels deep through aliases, written two deep.
fn nested_aliases(n: usize, map: bool) -> String {
    let wrap = |inner: &str| match map {
        true => format!("{{x: {inner}}}"),
        false => format!("[{inner}]"),
    };
    let mut text = format!(".a0: &a0 {}\n", wrap("glpat-secret"));
    for k in 1..n {
        text += &format!(".a{k}: &a{k} {}\n", wrap(&format!("*a{}", k - 1)));
    }
    text
}

/// V1e1a.T29k (D549): 300 nested aliases (90 000 nodes expanded, under the
/// node cap) nest past 256 levels at `.a255` (line 256): refused by line.
#[test]
fn external_ok_alias_nesting_is_error() {
    for map in [false, true] {
        let err = small_stack(move || external_ok(&nested_aliases(300, map)));
        assert_eq!(err, Err("invalid YAML at line 256".into()), "map {map}");
        let ok = small_stack(move || external_ok(&nested_aliases(255, map)));
        assert_eq!(ok, Ok(()), "map {map}");
    }
}

/// V1e1a.T29o (D558): 1 MiB of flow text 100 sequences deep holds paths of
/// about 1.2 GB; past the parse's path budget it is `too large`.
#[test]
fn external_ok_path_budget_too_large() {
    let depth = 100;
    let ones = "1,".repeat(((1 << 20) - 2 * depth - 13) / 2);
    let text = format!(
        "{}glpat-secret,{ones}1{}",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    assert!(text.len() <= 1 << 20);
    assert_eq!(external_ok(&text), Err("too large".into()));
}
