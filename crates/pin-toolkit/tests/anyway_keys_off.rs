//! V1e1c.T0b: the keys-off goldens of resolve-anyway cases D and E, recorded
//! on BA's code (`4728b9ed`, before any V1e-1c production change). From then
//! on they are the byte-for-byte proof that with every D/E key off a run
//! equals BA's (GOLD2): rows, JSON, stderr, exit code, the registry stub's
//! request log and every file. Each case runs under `ANYWAY_OFF` and, except
//! `followed_conflict`, under `ANYWAY_ALL` (A–C on, D/E off); the conflict's
//! A-on row is D612's change (T23).
#![cfg(all(unix, feature = "gitlab-ci", feature = "helm"))]

mod support;

use support::{ANYWAY_ALL, ANYWAY_OFF, Served, StubOpts, ceiling, run_stub_with};

const UNSEEN_CI: &str = include_str!("fixtures/anyway-unseen/.gitlab-ci.yml");
const UNSEEN_GLOBAL: &str = include_str!("fixtures/anyway-unseen/global-config.toml");

const FOLLOWED_CI: &str = include_str!("fixtures/anyway-followed-d/.gitlab-ci.yml");
const FOLLOWED_GLOBAL: &str = include_str!("fixtures/anyway-followed-d/global-config.toml");
const FOLLOWED_TAG: &str = include_str!("fixtures/anyway-followed-d/gitlab/teama/ci-lib/tag.yml");
static FOLLOWED_SERVED: [Served; 1] = [("teama/ci-lib", "tag.yml", FOLLOWED_TAG)];

const CONFLICT_CI: &str = include_str!("fixtures/anyway-followed-conflict/.gitlab-ci.yml");
const CONFLICT_TAG: &str =
    include_str!("fixtures/anyway-followed-conflict/gitlab/teama/ci-lib/tag.yml");
static CONFLICT_SERVED: [Served; 1] = [("teama/ci-lib", "tag.yml", CONFLICT_TAG)];

static NONE: [Served; 0] = [];

/// S60 with a `template:` include (row 63) in place of the project include.
const TEMPLATE_CI: &str = "include:\n  - template: Security/SAST.gitlab-ci.yml\nvariables:\n  REG: registry.example.com/teama-docker-dev-local\n  TAG: \"1.0\"\n  T2: \"2.0\"\napp:\n  image: $REG/app:$TAG\ntool:\n  image: $REG/tool:$T2\nlit:\n  image: $REG/lit:1.0\n";
/// S60's script-reader shape (V rev. 7 M2): `APP_VERSION` is also read by a
/// `script:` line, with an unread include.
const SCRIPT_CI: &str = "include:\n  - project: teama/ci-lib\n    file: lib.yml\nvariables:\n  APP_VERSION: \"2.4.1\"\napp:\n  image: registry.example.com/teama-docker-dev-local/app:$APP_VERSION\n  script:\n    - docker push registry.example.com/teama-docker-dev-local/app:$APP_VERSION-$CI_COMMIT_TAG\n";
/// S60's different-artifacts shape: `TAG` for two artifacts, an unread include.
const ARTIFACTS_CI: &str = "include:\n  - project: teama/ci-lib\n    file: lib.yml\nvariables:\n  REG: registry.example.com/teama-docker-dev-local\n  TAG: \"1.0\"\napp:\n  image: $REG/app:$TAG\ntool:\n  image: $REG/tool:$TAG\n";

/// One keys-off case: a pipeline, what the stub serves, the extra argv.
struct Case {
    name: &'static str,
    ci: &'static str,
    global: &'static str,
    served: &'static [Served],
    flags: &'static [&'static str],
    /// Also under `ANYWAY_ALL` (A–C on).
    all: bool,
}

const CASES: [Case; 7] = [
    Case {
        name: "unseen",
        ci: UNSEEN_CI,
        global: UNSEEN_GLOBAL,
        served: &NONE,
        flags: &[],
        all: true,
    },
    Case {
        name: "unseen_follow_false",
        ci: UNSEEN_CI,
        global: UNSEEN_GLOBAL,
        served: &NONE,
        flags: &["--no-follow"],
        all: true,
    },
    Case {
        name: "unseen_template",
        ci: TEMPLATE_CI,
        global: UNSEEN_GLOBAL,
        served: &NONE,
        flags: &[],
        all: true,
    },
    Case {
        name: "unseen_script_reader",
        ci: SCRIPT_CI,
        global: UNSEEN_GLOBAL,
        served: &NONE,
        flags: &[],
        all: true,
    },
    Case {
        name: "unseen_artifacts",
        ci: ARTIFACTS_CI,
        global: UNSEEN_GLOBAL,
        served: &NONE,
        flags: &[],
        all: true,
    },
    Case {
        name: "followed_d",
        ci: FOLLOWED_CI,
        global: FOLLOWED_GLOBAL,
        served: &FOLLOWED_SERVED,
        flags: &["--api-includes"],
        all: true,
    },
    Case {
        name: "followed_conflict",
        ci: CONFLICT_CI,
        global: FOLLOWED_GLOBAL,
        served: &CONFLICT_SERVED,
        flags: &["--api-includes"],
        all: false,
    },
];

/// The scratch folders' names carry the process id: `<dir>`.
fn redacted(text: &str) -> String {
    let at = regex::escape(&ceiling().to_string_lossy());
    let dir = regex::Regex::new(&format!(r"{at}/[A-Za-z0-9_-]+-\d+")).unwrap();
    dir.replace_all(text, "<dir>").into_owned()
}

/// One run: argv, exit code, stdout, stderr, the stub's requests and every
/// file after the run (`unchanged` when equal to its input).
async fn rendered(case: &Case, table: &str, mode: &str, label: &str) -> String {
    let config = format!("version = 1\n{table}");
    let files = [(".gitlab-ci.yml", case.ci), (".pin-toolkit.toml", &config)];
    let mut argv = vec!["pin-toolkit", mode, "--gitlab-host", "gitlab.example.com"];
    argv.extend_from_slice(case.flags);
    let opts = StubOpts {
        global: Some(case.global),
        ..StubOpts::default()
    };
    let name = format!(
        "keysoff-{}-{label}-{}",
        case.name,
        mode.trim_start_matches('-')
    );
    let run = run_stub_with(&name, &files, &[], case.served, &argv, &opts).await;
    let mut text = format!(
        "$ {}\nexit {}\n--- stdout\n{}--- stderr\n{}--- requests\n{}\n",
        argv.join(" "),
        run.out.code,
        run.out.stdout,
        run.out.stderr,
        run.requests.join("\n"),
    );
    for (rel, now) in &run.files {
        let input = files.iter().find(|(r, _)| r == rel).map(|(_, t)| *t);
        match input == Some(now.as_str()) {
            true => text.push_str(&format!("=== {rel}: unchanged\n")),
            false => text.push_str(&format!("=== {rel}\n{now}")),
        }
    }
    redacted(&text)
}

/// Every case × config × format as an insta snapshot `anyway_keys_off__*`.
#[tokio::test]
async fn keys_off_goldens() {
    for case in &CASES {
        let tables = [("off", ANYWAY_OFF), ("all", ANYWAY_ALL)];
        for (label, table) in tables.iter().filter(|(l, _)| case.all || *l == "off") {
            for mode in ["-v", "--json"] {
                let text = rendered(case, table, mode, label).await;
                let name = format!("{}_{label}_{}", case.name, mode.trim_start_matches('-'));
                insta::assert_snapshot!(name, text);
            }
        }
    }
}
