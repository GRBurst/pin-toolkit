//! The edited file and the human rows of every fixture as insta snapshots.
//! The registry is a fake whose digests derive from the request, so a new
//! fixture needs no new mock. Accept with `INSTA_UPDATE=always`, review with
//! `git diff`.
mod common;

use common::*;
use pin_core::report::Report;

/// Make `\r` and a missing final newline visible; insta normalises both.
fn visible(text: &str) -> String {
    let mut out = text.replace('\r', "␍");
    if !text.ends_with('\n') {
        out.push_str("\n[no newline at end of file]");
    }
    out
}

#[tokio::test]
async fn fixture_snapshots() {
    let reg = Registry::start().await;
    for fx in fixtures() {
        let run = reg.run("snap", fx.stem, fx.mode, &fx.text).await;
        insta::assert_snapshot!(format!("{}__file", fx.stem), visible(&run.after));
        let rows = run
            .rows
            .into_iter()
            .map(|mut r| {
                r.file = format!("{}.yaml", fx.stem);
                r
            })
            .collect();
        insta::assert_snapshot!(
            format!("{}__human", fx.stem),
            visible(&Report::new(rows).render_human())
        );
    }
}

#[test]
fn visible_marks_cr_and_missing_newline() {
    assert_eq!(visible("a\r\nb"), "a␍\nb\n[no newline at end of file]");
    assert_eq!(visible("a\n"), "a\n");
}
