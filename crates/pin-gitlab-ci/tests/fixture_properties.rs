//! M5a: properties every fixture must satisfy, derived from the code under
//! test (new fixtures are picked up by the glob in `common::fixtures`):
//! - byte-exact: an edit changes only reference bytes (plus one inserted
//!   trailing comment per line);
//! - idempotent: a second run edits nothing;
//! - one comment per line (R1, C11): that inserted comment has one `#`;
//! - CRLF kept, comments before `\r\n` and present on every pinned
//!   component/include line (R2, C12).
mod common;

use common::*;
use pin_core::edit::Splice;
use pin_core::files::MemFiles;
use pin_core::plugin::{Finding, KindSet, Plugin, ProjectEnv, Selection};
use pin_core::report::{Notice, ReasonClass, Report, Row, Status};
use pin_gitlab_ci::{GitlabCi, KINDS};

/// A pinned row on `line` (1-based) turning `old` into `new`.
fn row(line: usize, old: &str, new: &str) -> Row {
    Row {
        plugin: "gitlab-ci",
        kind: "image",
        file: "t.yml".into(),
        line,
        reference: old.into(),
        old: old.into(),
        new: Some(new.into()),
        status: Status::Pinned,
        reason: None,
        reason_class: None,
        var: None,
        follow_up: None,
        notice: Notice::Plain,
    }
}

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

#[tokio::test]
async fn byte_exact_over_all_fixtures() {
    let fakes = start_fakes().await;
    let mut failures = Vec::new();
    for fx in fixtures() {
        for m in modes(&fx.name) {
            let p = scratch_copy(&fx, m, "bytes");
            let r1 = pin_once(&fakes, &p, m).await;
            if let Err(msg) = check_byte_exact(&fx.text, &read(&p), &r1) {
                failures.push(format!("{}/{}: {msg}", fx.name, m.tag()));
            }
            std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn idempotent_over_all_fixtures() {
    let fakes = start_fakes().await;
    let mut failures = Vec::new();
    for fx in fixtures() {
        for m in modes(&fx.name) {
            let p = scratch_copy(&fx, m, "idem");
            let r1 = pin_once(&fakes, &p, m).await;
            let e1 = read(&p);
            let r2 = pin_once(&fakes, &p, m).await;
            let e2 = read(&p);
            if let Err(msg) = check_idempotent(&r1, &e1, &r2, &e2) {
                failures.push(format!("{}/{}: {msg}", fx.name, m.tag()));
            }
            std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// R1 (C11): several refs pinned on one line share one trailing comment.
#[tokio::test]
async fn one_comment_per_line_over_all_fixtures() {
    let fakes = start_fakes().await;
    let mut failures = Vec::new();
    for fx in fixtures() {
        for m in modes(&fx.name) {
            let p = scratch_copy(&fx, m, "onecomment");
            let r1 = pin_once(&fakes, &p, m).await;
            match check_byte_exact(&fx.text, &read(&p), &r1) {
                Err(msg) => failures.push(format!("{}/{}: {msg}", fx.name, m.tag())),
                Ok(lines) => {
                    for (i, ins) in lines.iter().enumerate() {
                        if let Some(ins) = ins.as_ref().filter(|s| s.text.matches('#').count() != 1)
                        {
                            failures.push(format!(
                                "{}/{} line {}: inserted {:?}",
                                fx.name,
                                m.tag(),
                                i + 1,
                                ins.text
                            ));
                        }
                    }
                }
            }
            std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Run every fixture/mode once and apply `check` to (original, edited,
/// report, insertions); collect failures.
async fn over_all_fixtures(
    tag: &str,
    check: impl Fn(&str, &str, &Report, &[Option<Insertion>]) -> Result<(), String>,
) -> Vec<String> {
    let fakes = start_fakes().await;
    let mut failures = Vec::new();
    for fx in fixtures() {
        for m in modes(&fx.name) {
            let p = scratch_copy(&fx, m, tag);
            let r1 = pin_once(&fakes, &p, m).await;
            let e1 = read(&p);
            let res = check_byte_exact(&fx.text, &e1, &r1)
                .and_then(|ins| check(&fx.text, &e1, &r1, &ins));
            if let Err(msg) = res {
                failures.push(format!("{}/{}: {msg}", fx.name, m.tag()));
            }
            std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        }
    }
    failures
}

/// R2 (C12): CRLF lines keep `\r\n`; comments go before it.
#[tokio::test]
async fn crlf_preserved_over_all_fixtures() {
    let failures = over_all_fixtures("crlf", |o, e, _, ins| check_crlf(o, e, ins)).await;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// R2 (C12): every pinned component/include line without a comment gets one.
#[tokio::test]
async fn pinned_ref_comments_present_over_all_fixtures() {
    let failures =
        over_all_fixtures("comments", |o, _, r, ins| check_comments_present(o, r, ins)).await;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn checker_rejects_flipped_byte() {
    let o = "a: x\nb: y\n";
    let rows = Report::new(vec![row(1, "x", "x@sha256:1")]);

    let flipped = "a: x@sha256:1\nb: Y\n";
    assert!(check_byte_exact(o, flipped, &rows).is_err());

    let clean = "a: x@sha256:1\nb: y\n";
    assert_eq!(check_byte_exact(o, clean, &rows).unwrap(), vec![None, None]);

    let commented = "a: x@sha256:1  # c\nb: y\n";
    assert_eq!(
        check_byte_exact(o, commented, &rows).unwrap(),
        vec![
            Some(Insertion {
                at: 4,
                text: "  # c".into()
            }),
            None
        ]
    );

    let absent = Report::new(vec![row(1, "x", "x@sha256:2")]);
    assert!(check_byte_exact(o, clean, &absent).is_err());
}

/// Review L7 / P-span: every replacement is exactly the span of one
/// discovered target (injective), keeps the finding's `old`, and the
/// combined comment lands in byte order — checked against the spans
/// `discover` reports, not against the rows.
#[tokio::test]
async fn edits_touch_only_reference_spans_over_all_fixtures() {
    let fakes = start_fakes().await;
    let mut failures = Vec::new();
    for fx in fixtures() {
        for m in modes(&fx.name) {
            let p = scratch_copy(&fx, m, "spans");
            pin_once(&fakes, &p, m).await;
            let e1 = read(&p);
            let findings = plan_once(&fakes, &fx.name, &fx.text, m).await;
            if let Err(msg) = check_spans(&fx.text, &e1, &findings) {
                failures.push(format!("{}/{}: {msg}", fx.name, m.tag()));
            }
            std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A pinned finding on `line` (0-based) with the given edits.
fn finding(line: usize, old: &str, edits: Vec<Splice>) -> Finding {
    Finding {
        line,
        kind: "image",
        reference: old.into(),
        old: old.into(),
        new: Some("new".into()),
        status: Status::Pinned,
        reason: None,
        reason_class: None,
        edits,
        follow_up: None,
        notice: Notice::Plain,
    }
}

#[test]
fn span_checker_rejects_wrong_occurrence() {
    // targets: `a:1` at 11..14 and 16..19
    let o = "services: [a:1, a:1]\n";
    let second = || finding(0, "a:1", vec![Splice::replace(16, 19, "a:1@x")]);

    let right = "services: [a:1, a:1@x]\n";
    assert_eq!(check_spans(o, right, &[second()]), Ok(()));

    // the other occurrence was edited: same bytes in `old`, different place
    let wrong = "services: [a:1@x, a:1]\n";
    let err = check_spans(o, wrong, &[second()]).unwrap_err();
    assert!(err.contains("byte order"), "{err}");

    // not the span of any target
    let off = finding(0, "a:1", vec![Splice::replace(12, 15, "a:1@x")]);
    let err = check_spans(o, "services: [aa:1@x, a:1]\n", &[off]).unwrap_err();
    assert!(err.contains("not the span of a discovered target"), "{err}");

    // two findings on one target: an `Err`, not an `apply` panic
    let twice = [
        finding(0, "a:1", vec![Splice::replace(11, 14, "a:1@x")]),
        finding(0, "a:1", vec![Splice::replace(11, 14, "a:1@y")]),
    ];
    let err = check_spans(o, right, &twice).unwrap_err();
    assert!(err.contains("two findings"), "{err}");

    // an insertion that is not at the line end
    let stray = finding(
        0,
        "a:1",
        vec![
            Splice::replace(16, 19, "a:1@x"),
            Splice::insert(5, "  # a:1"),
        ],
    );
    let err = check_spans(o, "servi  # a:1ces: [a:1, a:1@x]\n", &[stray]).unwrap_err();
    assert!(err.contains("not at the line end"), "{err}");
}

/// D217, VD56: a row is skipped or unresolved iff it carries a reason class.
#[tokio::test]
async fn every_skip_has_a_class() {
    let failures = over_all_fixtures("class", |_, _, r, _| {
        for row in &r.results {
            let skip = matches!(row.status, Status::Skipped | Status::Unresolved);
            if skip != row.reason_class.is_some() {
                return Err(format!(
                    "line {}: {:?} with class {:?}",
                    row.line, row.status, row.reason_class
                ));
            }
        }
        Ok(())
    })
    .await;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// V §5.2, D487: `Failed.as_seen` is case E's alone: the failure of a use whose
/// only cause is an include that was not read, never a policy refusal.
fn check_as_seen(label: &str, text: &str, seen: &mut usize) -> Result<(), String> {
    let files = MemFiles::new().run(".gitlab-ci.yml", text);
    let env = ProjectEnv {
        gitlab_primary: "gitlab.example.com".into(),
        gitlab_explicit: true,
        unseen_include: true,
        ..ProjectEnv::default()
    };
    let sel = Selection::from(KindSet::defaults(&KINDS));
    let Some(project) = GitlabCi.project(&files, &env, &sel) else {
        return Ok(());
    };
    for f in project.uses.iter().filter_map(|u| u.value.as_ref().err()) {
        if f.as_seen.is_none() {
            continue;
        }
        *seen += 1;
        let t = f.reason.text.strip_prefix("include ").unwrap_or("");
        let unread = [" is not read", " could not be read", " is not followed"];
        let ok = f.reason.class == ReasonClass::Follow
            && unread.iter().any(|m| t.contains(m))
            && f.refused.is_none();
        if !ok {
            return Err(format!("{label}: {:?} {}", f.reason.class, f.reason.text));
        }
    }
    Ok(())
}

#[test]
fn as_seen_only_case_e() {
    let mut seen = 0;
    let mut failures = Vec::new();
    for fx in fixtures() {
        failures.extend(check_as_seen(&fx.name, &fx.text, &mut seen).err());
    }
    // The S60 shape and the refusals a policy check makes (not in the corpus,
    // whose glob also feeds the snapshots; plan review L5).
    let head = "include:\n  - project: teama/ci-lib\n    file: lib.yml\n";
    let jobs = [
        "variables:\n  TAG: \"1\"\nbuild:\n  image: app:$TAG\n",
        "build:\n  image: $CI_REGISTRY_IMAGE\n",
        "variables:\n  TAG: \"a\\x62\"\nbuild:\n  image: app:$TAG\n",
    ];
    let mut inline = 0;
    for (i, job) in jobs.iter().enumerate() {
        // With the unread include a use fails by it; without, a policy check
        // may refuse it (`refused`, D486), never as case E.
        let text = format!("{head}{job}");
        failures.extend(check_as_seen(&format!("unread {i}"), &text, &mut inline).err());
        failures.extend(check_as_seen(&format!("read {i}"), job, &mut seen).err());
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // Not vacuous: the S60 shape has one.
    assert_eq!(inline, 1, "only the S60 shape (case E) carries as_seen");
}
