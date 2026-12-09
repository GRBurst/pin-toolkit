//! V1e1a.T29b (checkpoint H2, D545): hostile nesting through the binary,
//! on a 2 MiB thread (a tokio worker's stack): a run file and a followed
//! file of `"- " * 20000` (40 KB) are parse errors naming the line, never
//! a stack overflow; at the cap (256) both are read.
#![cfg(all(feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{MARKER, Run, Served, assert_no_marker, run_stub};

const HOST: [&str; 2] = ["--gitlab-host", "gitlab.example.com"];
const INCLUDE: &str = "include:\n  - project: teama/ci-lib\n    file: deep.yml\napp:\n  image: registry.example.com/teama/app:$TAG\n";

/// `n` nested block sequences around `leaf`, on one line.
fn deep(n: usize, leaf: &str) -> String {
    format!("{}{leaf}", "- ".repeat(n))
}

/// [`run_stub`] on a fresh 2 MiB thread with its own runtime.
fn small_stack(name: &'static str, run_file: String, followed: String) -> Run {
    let served: &'static [Served] = Box::leak(Box::new([(
        "teama/ci-lib",
        "deep.yml",
        &*Box::leak(followed.into_boxed_str()),
    )]));
    let t = std::thread::Builder::new().stack_size(2 << 20);
    let run = t
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let argv = ["pin-toolkit", "-v", HOST[0], HOST[1], "--api-includes"];
            let files = [(".gitlab-ci.yml", run_file.as_str())];
            rt.block_on(run_stub(name, &files, &[], served, &argv))
        })
        .unwrap()
        .join()
        .unwrap();
    assert_no_marker(&run);
    run
}

#[test]
fn deep_run_file_is_a_parse_error() {
    let run = small_stack("deep-run", deep(20_000, "x"), String::new());
    // Exit 2 and scan's parse error, as for any invalid run file.
    assert_eq!(run.out.code, 2, "{}", run.out.stderr);
    let error = "pin-toolkit: .gitlab-ci.yml:1: invalid YAML: nesting deeper than 256 levels\n";
    assert!(run.out.stderr.contains(error), "{}", run.out.stderr);
    let at_cap = small_stack("deep-run-cap", deep(256, "x"), String::new());
    assert_eq!(at_cap.out.code, 0, "{}", at_cap.out.stderr);
}

#[test]
fn deep_followed_file_is_not_read() {
    let run = small_stack("deep-followed", INCLUDE.into(), deep(20_000, MARKER));
    assert_eq!(run.files_api.len(), 1, "{:?}", run.files_api);
    let warning = "pin-toolkit: warning: include teama/ci-lib:deep.yml could not be read (invalid YAML at line 1)";
    assert!(run.out.stderr.contains(warning), "{}", run.out.stderr);
    // At the cap (a mapping and 255 sequences) the file is read and walked.
    let capped = format!("k:\n  {}", deep(255, MARKER));
    let at_cap = small_stack("deep-followed-cap", INCLUDE.into(), capped);
    assert_eq!(at_cap.files_api.len(), 1, "{:?}", at_cap.files_api);
    assert!(
        !at_cap.out.stderr.contains("warning:"),
        "{}",
        at_cap.out.stderr
    );
    assert!(
        at_cap
            .out
            .stderr
            .contains("$TAG is not defined in the CI files"),
        "{}",
        at_cap.out.stderr
    );
}

/// `n` hidden anchors, each nesting the one before (`.a<k>: &a<k> [*a<k-1>]`, or
/// `{x: *a<k-1>}` as a map): through aliases `a<k>` is `k + 1` levels deep,
/// written two deep. `job` uses the last in `script` and `variables`.
fn nested_aliases(n: usize, map: bool, leaf: &str) -> String {
    let wrap = |inner: &str| match map {
        true => format!("{{x: {inner}}}"),
        false => format!("[{inner}]"),
    };
    let mut text = format!(".a0: &a0 {}\n", wrap(leaf));
    for k in 1..n {
        text += &format!(".a{k}: &a{k} {}\n", wrap(&format!("*a{}", k - 1)));
    }
    let job = "job:\n  image: registry.example.com/teama/app:$TAG\n";
    let last = n - 1;
    text + job + &format!("  script: *a{last}\n  variables: {{V: *a{last}}}\n")
}

/// V1e1a.T29k (D549): 3000 nested aliases build a value 3000 levels deep; the
/// first alias past 256 levels (`.a255`, line 256: the root, its own
/// collection and `a254`'s 255) makes the run file a parse error.
#[test]
fn alias_nesting_run_file_is_a_parse_error() {
    for map in [false, true] {
        let run = small_stack(
            "alias-deep-run",
            nested_aliases(3000, map, "x"),
            String::new(),
        );
        assert_eq!(run.out.code, 2, "map {map}: {}", run.out.stderr);
        let error = "pin-toolkit: .gitlab-ci.yml:256: invalid YAML: nesting deeper than 256 levels (through aliases)\n";
        assert!(
            run.out.stderr.contains(error),
            "map {map}: {}",
            run.out.stderr
        );
    }
    // At the cap: `job.variables.V` is 3 + 253 levels deep, and walked.
    let at_cap = small_stack(
        "alias-deep-cap",
        nested_aliases(253, false, "x"),
        String::new(),
    );
    assert_eq!(at_cap.out.code, 0, "{}", at_cap.out.stderr);
}

/// V1e1a.T29k (D549): such a followed file is not read, by line. At 300
/// anchors it stays under the node cap (3000 are `too large` first).
#[test]
fn alias_nesting_followed_file_is_not_read() {
    for map in [false, true] {
        let deep = nested_aliases(300, map, MARKER);
        let run = small_stack("alias-deep-followed", INCLUDE.into(), deep);
        assert_eq!(run.files_api.len(), 1, "{:?}", run.files_api);
        let warning = "pin-toolkit: warning: include teama/ci-lib:deep.yml could not be read (invalid YAML at line 256)";
        assert!(
            run.out.stderr.contains(warning),
            "map {map}: {}",
            run.out.stderr
        );
    }
    let capped = nested_aliases(253, true, MARKER);
    let at_cap = small_stack("alias-deep-followed-cap", INCLUDE.into(), capped);
    assert!(
        !at_cap.out.stderr.contains("warning:"),
        "{}",
        at_cap.out.stderr
    );
}

/// `n` anchors, each merging the one before: a chain of `n` alias hops at
/// nesting depth 2; `variables` merges the last.
fn chain(n: usize) -> String {
    let mut text = String::from(".a0: &a0\n  T0: \"1\"\n");
    for k in 1..n {
        text += &format!(".a{k}: &a{k}\n  <<: *a{}\n  T{k}: \"1\"\n", k - 1);
    }
    text + &format!("variables:\n  <<: *a{}\n  TAG: \"1.0\"\n", n - 1)
}

/// V1e1a.T29e (D548): 3000 alias hops in a run file (no node budget there;
/// the nesting cap bounds no hop) are walked without a stack overflow; the
/// use is skipped by the model's unit budget, as any model that large.
#[test]
fn alias_chain_run_file() {
    let image = "app:\n  image: registry.example.com/teama/app:$TAG\n";
    let text = format!("{}{image}", chain(3000));
    let run = small_stack("alias-chain", text, String::new());
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    let row = ".gitlab-ci.yml:9004  gitlab-ci:image  skipped (the project model exceeds its limit";
    assert!(run.out.stdout.contains(row), "{}", run.out.stdout);
}

/// `levels` references `.r<i>`, each 250 sequences deep written, the next
/// one at its bottom: resolved, `.r<levels-1>` is about `levels` × 250 deep.
fn nested_references(levels: usize) -> String {
    let deep = |inner: &str| format!("  k:\n    {}{inner}\n", "- ".repeat(250));
    let mut text = format!(".r0:\n{}", deep("x"));
    for i in 1..levels {
        text += &format!(".r{i}:\n{}", deep(&format!("!reference [.r{}]", i - 1)));
    }
    text
}

/// V1e1a.T29l (D555): 10 nested references, each 250 levels deep written,
/// resolve to a value past 256 levels: the pipeline's uses are skipped with
/// a value-free reason, never a stack overflow (2 MiB thread).
#[test]
fn reference_nesting_is_skipped() {
    let job = "job:\n  image: registry.example.com/teama/app:$TAG\n  script: !reference [.r9]\n";
    let run = small_stack("ref-deep", nested_references(10) + job, String::new());
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    let why = "!reference resolution nests deeper than 256 levels";
    assert!(run.out.stdout.contains(why), "{}", run.out.stdout);
}

/// `n` top-level hops `.r<i>: !reference [.r<i+1>]` (`refs`) or
/// `.r<i>: {extends: .r<i+1>}`, the last one ending in `leaf`.
fn hops(n: usize, refs: bool, leaf: &str) -> String {
    let mut text = String::with_capacity(n * 32);
    for i in 0..n {
        let next = i + 1;
        text += &match refs {
            true => format!(".r{i}: !reference [.r{next}]\n"),
            false => format!(".r{i}: {{extends: .r{next}}}\n"),
        };
    }
    text + &format!(".r{n}: {{L: {leaf}}}\n")
}

/// V1e1a.T29n (D557): 20 000-hop `!reference` and `extends` chains, in a
/// run file and in a followed file, stop at their limits (10, 11) before
/// descending: the pipeline's uses are skipped with today's texts, never a
/// stack overflow (2 MiB thread, debug).
#[test]
fn reference_and_extends_chains_bounded() {
    let job = "job:\n  image: registry.example.com/teama/app:$TAG\n";
    let cases = [
        (true, "nests more than 10 levels"),
        (false, "extends: nesting too deep (more than 11 levels)"),
    ];
    for (refs, why) in cases {
        let run_file = format!("{job}{}", hops(20_000, refs, "x"));
        let run = small_stack("chain-run", run_file, String::new());
        assert_eq!(run.out.code, 0, "{}", run.out.stderr);
        assert!(run.out.stdout.contains(why), "{why}: {}", run.out.stdout);
        let followed = small_stack("chain-followed", INCLUDE.into(), hops(20_000, refs, MARKER));
        assert_eq!(followed.files_api.len(), 1, "{:?}", followed.files_api);
        let out = &followed.out;
        assert!(!out.stderr.contains("could not be read"), "{}", out.stderr);
        assert!(out.stdout.contains(why), "{why}: {}", out.stdout);
    }
}

/// 1 MiB of flow text: `depth` sequences around `first` and `1`s.
fn deep_flow(depth: usize, first: &str) -> String {
    let ones = "1,".repeat(((1 << 20) - 2 * depth - first.len() - 1) / 2);
    format!("{}{first},{ones}1{}", "[".repeat(depth), "]".repeat(depth))
}

/// V1e1a.T29o (D558): past the parse's path budget (1 MiB at depth 100) a
/// run file exits 2 and a followed file is `too large`, both quickly.
#[test]
fn path_budget_run_and_followed() {
    let run = small_stack("paths-run", deep_flow(100, "x"), String::new());
    assert_eq!(run.out.code, 2, "{}", run.out.stderr);
    let error =
        "pin-toolkit: .gitlab-ci.yml:1: too large: the key paths of its values exceed 256 MiB\n";
    assert!(run.out.stderr.contains(error), "{}", run.out.stderr);
    let followed = small_stack("paths-followed", INCLUDE.into(), deep_flow(100, MARKER));
    assert_eq!(followed.files_api.len(), 1, "{:?}", followed.files_api);
    let warning =
        "pin-toolkit: warning: include teama/ci-lib:deep.yml could not be read (too large)";
    assert!(
        followed.out.stderr.contains(warning),
        "{}",
        followed.out.stderr
    );
}

/// Followed file `k` of the reviewer's H2 shape: `.x<k>.v` nests `depth`
/// flow mappings around a flow sequence of `items` ones (the marker rides
/// in a value nothing reads).
fn nested_items(k: usize, depth: usize, items: usize) -> String {
    format!(
        "variables:\n  UNUSED: \"{MARKER}\"\n.x{k}:\n  v: {}[{}1]{}\n",
        "{a: ".repeat(depth),
        "1,".repeat(items - 1),
        "}".repeat(depth)
    )
}

/// V1e1a.T46b (final review H2, D567): the path budget is the project's,
/// shared by its run files and followed files: medium followed files that
/// each fit (≈ 77–100 MB of paths) are read in want order until the next
/// would cross 256 MiB; that one and the later ones `could not be read
/// (too large)`. Before, each file had its own budget and all were read.
#[test]
fn path_budget_shared_across_followed_files() {
    let n = 4;
    let includes: String = (0..n)
        .map(|k| format!("  - project: teama/ci-lib\n    file: f{k}.yml\n"))
        .collect();
    let run_file =
        format!("include:\n{includes}app:\n  image: registry.example.com/teama/app:$TAG\n");
    let served: Vec<Served> = (0..n)
        .map(|k| {
            let text: &'static str = Box::leak(nested_items(k, 100, 30_000).into_boxed_str());
            let file: &'static str = Box::leak(format!("f{k}.yml").into_boxed_str());
            ("teama/ci-lib", file, text)
        })
        .collect();
    let served: &'static [Served] = Box::leak(served.into_boxed_slice());
    let t = std::thread::Builder::new().stack_size(2 << 20);
    let run = t
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let argv = ["pin-toolkit", "-v", HOST[0], HOST[1], "--api-includes"];
            let files = [(".gitlab-ci.yml", run_file.as_str())];
            rt.block_on(run_stub("paths-shared", &files, &[], served, &argv))
        })
        .unwrap()
        .join()
        .unwrap();
    assert_no_marker(&run);
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert_eq!(run.files_api.len(), n, "{:?}", run.files_api);
    let refused = |k: usize| {
        let w = format!(
            "pin-toolkit: warning: include teama/ci-lib:f{k}.yml could not be read (too large)"
        );
        run.out.stderr.contains(&w)
    };
    // The first two always fit; the last never does; a refused file is
    // followed only by refused files (want order, not completion order).
    assert!(!refused(0) && !refused(1), "{}", run.out.stderr);
    assert!(refused(n - 1), "{}", run.out.stderr);
    let first = (0..n).find(|&k| refused(k)).unwrap();
    assert!((first..n).all(refused), "{}", run.out.stderr);
}

/// V1e1a.T46g (spot check F3, D572): one followed file included under
/// three spellings (`f.yml`, `./f.yml`, `.//f.yml`: one address) is read
/// once and takes its paths (≈ 77–100 MB) from the budget once, so `g.yml`
/// still fits and no spelling is warned (before: one charge per spelling,
/// a spelling or `g.yml` `could not be read (too large)`).
#[test]
fn path_budget_one_charge_per_address() {
    let run_file = "include:\n  - project: teama/ci-lib\n    file: f.yml\n  - project: \
                    teama/ci-lib\n    file: ./f.yml\n  - project: teama/ci-lib\n    file: \
                    .//f.yml\n  - project: teama/ci-lib\n    file: g.yml\napp:\n  image: \
                    registry.example.com/teama/app:$TAG\n";
    let text = |k| -> &'static str { Box::leak(nested_items(k, 100, 30_000).into_boxed_str()) };
    let served: &'static [Served] = Box::leak(Box::new([
        ("teama/ci-lib", "f.yml", text(0)),
        ("teama/ci-lib", "g.yml", text(1)),
    ]));
    let t = std::thread::Builder::new().stack_size(2 << 20);
    let run = t
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let argv = ["pin-toolkit", "-v", HOST[0], HOST[1], "--api-includes"];
            let files = [(".gitlab-ci.yml", run_file)];
            rt.block_on(run_stub("paths-spellings", &files, &[], served, &argv))
        })
        .unwrap()
        .join()
        .unwrap();
    assert_no_marker(&run);
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert_eq!(run.files_api.len(), 2, "{:?}", run.files_api);
    assert!(!run.out.stderr.contains("warning:"), "{}", run.out.stderr);
}

/// V1e1a.T46h (spot check F4, D573): four local run files (≈ 77–100 MB of
/// paths each) pass the per-file scan but cross the project's shared path
/// budget together in the model. The file that crosses it is named with
/// the shared budget's text, never "the key paths of its values" (untrue:
/// it is not too large alone).
#[test]
fn shared_budget_crossed_by_run_files_says_so() {
    let n = 4;
    let includes: String = (0..n)
        .map(|k| format!("  - local: .gitlab/ci/f{k}.yml\n"))
        .collect();
    let run_file =
        format!("include:\n{includes}app:\n  image: registry.example.com/teama/app:$TAG\n");
    let texts: Vec<String> = (0..n).map(|k| nested_items(k, 100, 30_000)).collect();
    let t = std::thread::Builder::new().stack_size(2 << 20);
    let run = t
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let names: Vec<String> = (0..n).map(|k| format!(".gitlab/ci/f{k}.yml")).collect();
            let mut files = vec![(".gitlab-ci.yml", run_file.as_str())];
            files.extend(
                names
                    .iter()
                    .map(String::as_str)
                    .zip(texts.iter().map(String::as_str)),
            );
            let argv = ["pin-toolkit", "-v", HOST[0], HOST[1]];
            rt.block_on(run_stub("paths-run-shared", &files, &[], &[], &argv))
        })
        .unwrap()
        .join()
        .unwrap();
    // The local files are the project's own (their marker is no followed
    // text), so no marker check.
    let out = &run.out.stdout;
    let shared = "too large: the key paths of this project's files exceed 256 MiB";
    assert!(out.contains(shared), "{out}\n{}", run.out.stderr);
    assert!(!out.contains("of its values exceed"), "{out}");
}
