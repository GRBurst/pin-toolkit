//! T29b (checkpoint H2, D545): hostile nesting is a value-free parse error,
//! never a stack overflow, on a 2 MiB thread (a tokio worker's stack).

use pin_core::plugin::Plugin;
use pin_gitlab_ci::GitlabCi;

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
    let err = small_stack(|| GitlabCi.external_ok(&deep(20_000)));
    assert_eq!(err, Err("invalid YAML at line 1".into()));
    // At the cap every walker of the check (node count, anchors) runs.
    let at_cap = small_stack(|| GitlabCi.external_ok(&deep(256)));
    assert_eq!(at_cap, Ok(()));
    // Anchors and aliases at the cap: the alias walk stays bounded.
    let aliased = format!("a: &a\n  {}x\nb: [*a, *a]\n", "- ".repeat(250));
    assert_eq!(small_stack(move || GitlabCi.external_ok(&aliased)), Ok(()));
}
