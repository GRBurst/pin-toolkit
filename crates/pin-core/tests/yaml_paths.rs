//! V1e1a.T29o (spot check 1a H3, D558): every scanned node holds its path
//! from the root, so a file's paths cost depth × values. The walker counts
//! the bytes they hold (`yaml::MAX_PATH_BYTES`); past it the file is a
//! value-free `ScanError` (`yaml::PATHS_TOO_LARGE`), so a hostile file is
//! refused before it allocates gigabytes.
//!
//! `path_budget_peak_rss` prints the peak RSS (`VmHWM`) and time of one
//! shape in its own process (release, `--ignored --nocapture`,
//! `PATH_PROBE=deep|realistic`).
#![cfg(feature = "yaml")]

use std::time::Instant;

use pin_core::yaml::{self, MAX_PATH_BYTES, PATHS_TOO_LARGE, ScanOpts};

/// The reviewer's shape: 1 MiB of flow text, `depth` sequences around one
/// sequence of `1`s (about 520 000 values at depth 100).
fn deep_flow(depth: usize) -> String {
    let ones = ((1 << 20) - 2 * depth) / 2;
    format!(
        "{}{}1{}",
        "[".repeat(depth),
        "1,".repeat(ones - 1),
        "]".repeat(depth)
    )
}

/// The largest realistic shape (D558's measurement): 100 000 values at
/// depth 20 under 8-byte keys (about 62 MB of paths).
fn realistic() -> String {
    let mut t = String::new();
    for d in 0..19 {
        t += &format!("{}key{d:04}:\n", "  ".repeat(d));
    }
    for i in 0..100_000 {
        t += &format!("{}k{i:07}: v\n", "  ".repeat(19));
    }
    t
}

#[test]
fn path_budget_refuses_deep_flow() {
    let text = deep_flow(100);
    let t = Instant::now();
    let err = yaml::tree(&text).expect_err("past the path budget");
    assert_eq!(err.msg, PATHS_TOO_LARGE);
    assert_eq!(err.line, Some(1));
    let opts = ScanOpts {
        mask_templates: false,
    };
    let err = yaml::scan(&text, opts).expect_err("scan shares the walker");
    assert_eq!(err.msg, PATHS_TOO_LARGE);
    println!("refused in {:.2} s", t.elapsed().as_secs_f64());
}

/// guard: the realistic shape stays at least 4 × under the budget.
#[test]
fn path_budget_keeps_realistic() {
    let docs = yaml::tree(&realistic()).expect("under the budget");
    assert_eq!(docs.len(), 1);
    const { assert!(MAX_PATH_BYTES >= 4 * 62_100_000) };
}

#[test]
#[ignore = "release: one shape per process"]
fn path_budget_peak_rss() {
    let Ok(probe) = std::env::var("PATH_PROBE") else {
        return; // not asked for: `--ignored` runs every ignored test
    };
    let text = match probe.as_str() {
        "deep" => deep_flow(100),
        "realistic" => realistic(),
        other => panic!("PATH_PROBE={other}"),
    };
    let t = Instant::now();
    let out = yaml::tree(&text).map(|d| d.len()).map_err(|e| e.msg);
    let secs = t.elapsed().as_secs_f64();
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let hwm = status.lines().find(|l| l.starts_with("VmHWM")).unwrap();
    println!(
        "PROBE {probe} bytes={} {out:?} secs={secs:.2} {hwm}",
        text.len()
    );
}
