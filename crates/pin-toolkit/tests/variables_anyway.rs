//! Resolve anyway at the binary level (V1d-3; V §5.4 step 4a, §5.9): the
//! §G.1 corpora and their keys-off goldens. The goldens were taken at B3
//! code (V1d3.T0b), before any resolve-anyway code existed, and are frozen
//! from then on: every off-state (no table, every key false, a `-match`
//! that matches no name) must reproduce them byte for byte (opt-in, T24).
#![cfg(all(unix, feature = "gitlab-ci"))]

mod support;

use std::collections::BTreeMap;

use support::{ceiling, run_pass_repo};

/// A §G.1 corpus: its files (`{H}` stands for [`H`]) and the paths the run
/// names after `gitlab-ci` (empty: the whole repository).
struct Corpus {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    paths: &'static [&'static str],
}

const CI: &str = ".gitlab-ci.yml";
/// `{H}` in a corpus stands for this repository path.
const H: &str = "registry.example.com/teama-docker-dev-local";

/// S55: one variable, two artifacts on one flow line (case A).
const S55: Corpus = Corpus {
    name: "s55",
    files: &[(
        CI,
        "variables:\n  SVC_VERSION: \"2.4.1\"\njob:\n  services: [{H}/api:$SVC_VERSION, {H}/worker:$SVC_VERSION]\n",
    )],
    paths: &[],
};
/// S55 as a block sequence: one comment per line.
const S55_BLOCK: Corpus = Corpus {
    name: "s55_block",
    files: &[(
        CI,
        "variables:\n  SVC_VERSION: \"2.4.1\"\njob:\n  services:\n    - {H}/api:$SVC_VERSION\n    - {H}/worker:$SVC_VERSION\n",
    )],
    paths: &[],
};
/// S55 with two variables of different tags on one flow line.
const S55_AB: Corpus = Corpus {
    name: "s55_ab",
    files: &[(
        CI,
        "variables:\n  A: \"2.4.1\"\n  B: \"2.5.0\"\njob:\n  services: [{H}/api:$A, {H}/worker:$B]\n",
    )],
    paths: &[],
};
/// S56 (S5's shape): the image and a script push read `APP_VERSION` (case B).
const S56: Corpus = Corpus {
    name: "s56",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\n  script:\n    - docker push {H}/app:$APP_VERSION-$CI_COMMIT_TAG\n",
    )],
    paths: &[],
};
/// S18: `PUSH_ARGS` reads `$TAG` and a script reads `PUSH_ARGS`.
const S18: Corpus = Corpus {
    name: "s18",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0\"\n  PUSH_ARGS: \"--destination {H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n  script:\n    - kaniko $PUSH_ARGS\n",
    )],
    paths: &[],
};
/// S19: `TC_IMAGE` reads `$TAG` and nothing reads `TC_IMAGE`.
const S19: Corpus = Corpus {
    name: "s19",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0\"\n  TC_IMAGE: \"{H}/app:$TAG\"\na:\n  image: {H}/app:$TAG\n",
    )],
    paths: &[],
};
/// S20: a sibling use that cannot be resolved (`$CI_COMMIT_TAG`).
const S20: Corpus = Corpus {
    name: "s20",
    files: &[(
        CI,
        "variables:\n  V: \"1.2.0\"\na:\n  image: {H}/app:$V-$CI_COMMIT_TAG\nb:\n  image: {H}/app:$V\n",
    )],
    paths: &[],
};
/// S35: `TAG` read by an image and by a service switched off by a rule.
const S35: Corpus = Corpus {
    name: "s35",
    files: &[
        (
            CI,
            "variables:\n  TAG: \"1.2.0\"\na:\n  image: {H}/app:$TAG\n  services:\n    - {H}/app:$TAG\n",
        ),
        (
            ".pin-toolkit.toml",
            "version = 1\n[[pin.rules]]\nwhat = \"gitlab-ci:service\"\nstyle = \"off\"\n",
        ),
    ],
    paths: &[],
};
/// S57 (S37): `APP_VERSION` forwarded to the downstream project `teama/b`.
const S57: Corpus = Corpus {
    name: "s57",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\ndeploy:\n  trigger:\n    project: teama/b\n",
    )],
    paths: &[],
};
/// S38: S57 with a downstream branch that cannot be read.
const S38: Corpus = Corpus {
    name: "s38",
    files: &[(
        CI,
        "variables:\n  APP_VERSION: \"1.2.0\"\na:\n  image: {H}/app:$APP_VERSION\ndeploy:\n  trigger:\n    project: teama/b\n    branch: feature\n",
    )],
    paths: &[],
};
/// S58 (S12): `TAG` is defined in a file outside the run (case C).
const S58: Corpus = Corpus {
    name: "s58",
    files: &[
        (
            CI,
            "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\n",
        ),
        ("vars.yml", "variables:\n  TAG: \"1.2.0\"\n"),
    ],
    paths: &[CI],
};
/// S25: two artifacts and a definition outside the run (cases A and C).
const S25: Corpus = Corpus {
    name: "s25",
    files: &[
        (
            CI,
            "include:\n  - local: vars.yml\napp:\n  image: {H}/app:$TAG\nworker:\n  image: {H}/worker:$TAG\n",
        ),
        ("vars.yml", "variables:\n  TAG: \"1.2.0\"\n"),
    ],
    paths: &[CI],
};
/// S61 (a): a template use, jobs that set `TAG` differently (rule 4).
const S61A: Corpus = Corpus {
    name: "s61a",
    files: &[(
        CI,
        ".tpl:\n  image: {H}/app:$TAG-alpine\na:\n  extends: .tpl\n  variables:\n    TAG: \"1.0\"\nb:\n  extends: .tpl\n  variables:\n    TAG: \"2.0\"\n",
    )],
    paths: &[],
};
/// S61 (b): `TAG` frozen by a conditional include (row 42).
const S61B: Corpus = Corpus {
    name: "s61b",
    files: &[
        (
            CI,
            "include:\n  - base.yml\n  - local: over.yml\n    rules:\n      - if: $X\njob:\n  image: {H}/app:$TAG\n",
        ),
        ("base.yml", "variables:\n  TAG: \"1.0\"\n"),
        ("over.yml", "variables:\n  TAG: \"2.0\"\n"),
    ],
    paths: &[],
};
/// S61 (c) (S44's run file): the only use is in a project include that is
/// not read.
const S61C: Corpus = Corpus {
    name: "s61c",
    files: &[(
        CI,
        "variables:\n  GO_IMAGE: registry.example.com/teamc-docker-virtual/golang:1.26\ninclude:\n  - project: teama/ci-templates\n    file: go.yml\n",
    )],
    paths: &[],
};
/// S61 (d): the definition already holds a digest; a script reads it.
const S61D: Corpus = Corpus {
    name: "s61d",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.2.0@sha256:1111111111111111111111111111111111111111111111111111111111111111\"\na:\n  image: {H}/app:$TAG\n  script:\n    - echo $TAG\n",
    )],
    paths: &[],
};
/// S61 (e): a template extended by two jobs, one `TAG`, a script reader.
const S61E: Corpus = Corpus {
    name: "s61e",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.0\"\n.base:\n  image: {H}/app:$TAG\na:\n  extends: .base\n  script:\n    - echo $TAG\nb:\n  extends: .base\n",
    )],
    paths: &[],
};
/// S61 (f): S61 (e) with job `b` overriding `TAG`.
const S61F: Corpus = Corpus {
    name: "s61f",
    files: &[(
        CI,
        "variables:\n  TAG: \"1.0\"\n.base:\n  image: {H}/app:$TAG\na:\n  extends: .base\n  script:\n    - echo $TAG\nb:\n  extends: .base\n  variables:\n    TAG: \"2.0\"\n",
    )],
    paths: &[],
};
/// The §G.3 lane control: `CTL_TAG` read by two artifacts (case A).
const CTL: Corpus = Corpus {
    name: "ctl",
    files: &[(
        CI,
        "variables:\n  CTL_TAG: \"1.0\"\nctl-a:\n  image: reg.example.com/ctl-a:$CTL_TAG\nctl-b:\n  image: reg.example.com/ctl-b:$CTL_TAG\n",
    )],
    paths: &[],
};

/// Every §G.1 corpus with a keys-off golden. Not S62's later-run input (it
/// changes by design, the opt-in exception) and not S66 (T33's fixture).
const CORPORA: [Corpus; 19] = [
    S55, S55_BLOCK, S55_AB, S56, S18, S19, S20, S35, S57, S38, S58, S25, S61A, S61B, S61C, S61D,
    S61E, S61F, CTL,
];

/// The modes every corpus runs in: (snapshot suffix, extra arguments).
const MODES: [(&str, &[&str]); 2] = [("default", &[]), ("no_variables", &["--no-variables"])];

/// `corpus`'s files with `{H}` expanded.
fn files_of(corpus: &Corpus) -> Vec<(&'static str, String)> {
    (corpus.files.iter())
        .map(|(rel, text)| (*rel, text.replace("{H}", H)))
        .collect()
}

/// `text` with every scratch root (`<ceiling>/pass-<n>-<pid>`) replaced by
/// `<root>`, so a golden never holds a path of this machine.
fn redacted(text: &str) -> String {
    let at = regex::escape(&ceiling().to_string_lossy());
    let root = regex::Regex::new(&format!(r"{at}/pass-\d+-\d+")).unwrap();
    root.replace_all(text, "<root>").into_owned()
}

/// One run of `pin-toolkit gitlab-ci <paths> <extra>` over `corpus`: exit
/// code, stdout, stderr and every file the run changed, as one text.
fn rendered(corpus: &Corpus, extra: &[&str]) -> String {
    let files = files_of(corpus);
    let before: Vec<(&str, &str)> = files.iter().map(|(r, t)| (*r, t.as_str())).collect();
    let args: Vec<&str> = (std::iter::once("gitlab-ci"))
        .chain(corpus.paths.iter().copied())
        .chain(extra.iter().copied())
        .collect();
    let (out, after) = run_pass_repo(&before, &args);
    let mut text = format!(
        "$ pin-toolkit {}\nexit {}\n--- stdout\n{}--- stderr\n{}",
        args.join(" "),
        out.code,
        out.stdout,
        out.stderr
    );
    let before: BTreeMap<&str, &str> = before.into_iter().collect();
    for (rel, now) in &after {
        match before[rel.as_str()] == now.as_str() {
            true => text.push_str(&format!("=== {rel}: unchanged\n")),
            false => text.push_str(&format!("=== {rel}\n{now}")),
        }
    }
    redacted(&text)
}

/// The keys-off golden of `corpus` in one mode: the human run, then the
/// `--json` run.
fn golden(corpus: &Corpus, mode: &[&str]) -> String {
    let json: Vec<&str> = mode.iter().copied().chain(["--json"]).collect();
    format!("{}{}", rendered(corpus, mode), rendered(corpus, &json))
}

/// T0b (plan review M5): every corpus × mode × format at B3 code, frozen as
/// `off_<corpus>_<mode>` (GOLD0).
#[test]
fn anyway_off_goldens() {
    for corpus in &CORPORA {
        for (mode, extra) in MODES {
            let name = format!("off_{}_{mode}", corpus.name);
            insta::assert_snapshot!(name, golden(corpus, extra));
        }
    }
}
