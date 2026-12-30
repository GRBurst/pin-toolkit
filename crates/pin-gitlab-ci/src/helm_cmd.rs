//! Recognition of `helm` chart commands in script lines (M7 §F.7). Options
//! of the commands are read with the Helm flag tables (T15).

use std::sync::Arc;

use crate::shell::{Script, Shape, Word, shape_of, tokenize};

/// A value token of an option (`--version 1.0.0` or `--version=1.0.0`): the
/// value's byte range in the script text, decoded value and shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Arg {
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub shape: Shape,
}

/// One `oci://` chart positional of a recognized helm command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChartUse {
    pub chart: Word,
    /// Shared by the charts of the command (D708).
    pub version: Option<Arc<Arg>>,
    pub devel: bool,
    pub problem: Option<String>,
}

/// Words that may precede a command word (§F.7 KEYWORDS; `nohup` is a
/// transparent wrapper, D86).
const KEYWORDS: &[&str] = &[
    "!", "{", "if", "then", "elif", "else", "do", "while", "until", "time", "exec", "command",
    "nohup",
];
const SUBCOMMANDS: &[&str] = &["install", "upgrade", "template", "pull", "fetch"];
const SHOW: &[&str] = &["show", "inspect"];
const SHOW_SUB: &[&str] = &["all", "chart", "readme", "values", "crds"];

/// `NAME=…` before a command word.
fn is_assignment(v: &str) -> bool {
    let Some((name, _)) = v.split_once('=') else {
        return false;
    };
    let mut cs = name.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_helm(v: &str) -> bool {
    v == "helm" || v.ends_with("/helm")
}

fn is_flag(v: &str) -> bool {
    v.starts_with('-') && v != "-"
}

/// `ParseBool` (pflag) true and false spellings for `--devel=B` (L3).
const BOOL_TRUE: &[&str] = &["1", "t", "T", "true", "TRUE", "True"];
const BOOL_FALSE: &[&str] = &["0", "f", "F", "false", "FALSE", "False"];

/// Helm v3.17.0 flags (§F.7; the same in v3.19.0 and v3.22.1, §A.1). The
/// hidden klog flags are deliberately absent: unknown, so fail-safe (L3).
const VALUE_LONG: &[&str] = &[
    "api-versions",
    "burst-limit",
    "ca-file",
    "cert-file",
    "description",
    "destination",
    "history-max",
    "jsonpath",
    "key-file",
    "keyring",
    "kube-apiserver",
    "kube-as-group",
    "kube-as-user",
    "kube-ca-file",
    "kube-context",
    "kube-tls-server-name",
    "kube-token",
    "kube-version",
    "kubeconfig",
    "labels",
    "name-template",
    "namespace",
    "output",
    "output-dir",
    "password",
    "post-renderer",
    "post-renderer-args",
    "qps",
    "registry-config",
    "repo",
    "repository-cache",
    "repository-config",
    "set",
    "set-file",
    "set-json",
    "set-literal",
    "set-string",
    "show-only",
    "timeout",
    "untardir",
    "username",
    "values",
    "version",
];
const VALUE_SHORT: &[char] = &['a', 'd', 'f', 'l', 'n', 'o', 's'];
const BOOL_LONG: &[&str] = &[
    "atomic",
    "cleanup-on-fail",
    "create-namespace",
    "debug",
    "dependency-update",
    "devel",
    "disable-openapi-validation",
    "dry-run",
    "enable-dns",
    "force",
    "generate-name",
    "help",
    "hide-notes",
    "hide-secret",
    "include-crds",
    "insecure-skip-tls-verify",
    "install",
    "is-upgrade",
    "kube-insecure-skip-tls-verify",
    "no-hooks",
    "pass-credentials",
    "plain-http",
    "prov",
    "recreate-pods",
    "release-name",
    "render-subchart-notes",
    "replace",
    "reset-then-reuse-values",
    "reset-values",
    "reuse-values",
    "skip-crds",
    "skip-schema-validation",
    "skip-tests",
    "take-ownership",
    "untar",
    "validate",
    "verify",
    "wait",
    "wait-for-jobs",
];
const BOOL_SHORT: &[char] = &['g', 'h', 'i'];

/// One argument word of a helm command, in order. `Pos` carries the unknown
/// flag written directly before it, if any.
enum Item<'a> {
    Pos(&'a Word, Option<String>),
    Version(Arg),
    Devel(bool),
    /// An option the policy cannot read safely (becomes the command's problem).
    Bad(&'static str),
}

/// The value of `--version=` whose raw value is `s[start..end]`.
fn value_arg(s: &str, start: usize, end: usize) -> Arg {
    let raw = &s[start..end];
    let value = match tokenize(raw).commands.as_slice() {
        [cmd] if cmd.len() == 1 => cmd[0].value.clone(),
        _ => raw.to_string(),
    };
    Arg {
        value,
        start,
        end,
        shape: shape_of(raw),
    }
}

/// The argument word `w` as a value (the word after `--version`).
fn word_arg(w: &Word) -> Arg {
    Arg {
        value: w.value.clone(),
        start: w.start,
        end: w.end,
        shape: w.shape,
    }
}

/// The arguments of a helm command (`--` ends the options), read with the
/// flag tables: value flags consume the next word (or the rest of a short
/// cluster), boolean flags consume nothing, `--x=…` is self-contained, an
/// unknown flag is remembered for the word right after it (§F.7 step 4).
fn items<'a>(s: &str, rest: &'a [Word]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    let mut only = false;
    let mut unknown: Option<String> = None;
    let mut k = 0;
    while k < rest.len() {
        let w = &rest[k];
        k += 1;
        let v = w.value.as_str();
        let before = unknown.take();
        if only || !is_flag(v) {
            out.push(Item::Pos(w, before));
        } else if v == "--" {
            only = true;
        } else if let Some(long) = v.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((n, b)) => (n, Some(b)),
                None => (long, None),
            };
            match (name, value) {
                // The value span needs the literal `--version=` raw prefix; any
                // other spelling (`"--version=1"`, `\--version=1`, `--'version'=1`)
                // or an empty value is not read.
                ("version", Some(b)) => {
                    let literal = s[w.start..w.end].starts_with("--version=");
                    if !literal {
                        out.push(Item::Bad("unsupported --version spelling"));
                    } else if b.is_empty() {
                        out.push(Item::Bad("--version without a value"));
                    } else {
                        out.push(Item::Version(value_arg(
                            s,
                            w.start + "--version=".len(),
                            w.end,
                        )));
                    }
                }
                ("version", None) => {
                    if let Some(next) = rest.get(k) {
                        k += 1;
                        out.push(Item::Version(word_arg(next)));
                    } else {
                        out.push(Item::Bad("--version without a value"));
                    }
                }
                ("devel", Some(b)) => {
                    if BOOL_TRUE.contains(&b) {
                        out.push(Item::Devel(true));
                    } else if BOOL_FALSE.contains(&b) {
                        out.push(Item::Devel(false));
                    } else {
                        out.push(Item::Bad("invalid --devel value"));
                    }
                }
                ("devel", None) => out.push(Item::Devel(true)),
                (_, Some(_)) => {}
                (_, None) if VALUE_LONG.contains(&name) => k += 1,
                (_, None) if BOOL_LONG.contains(&name) => {}
                (_, None) => unknown = Some(v.to_string()),
            }
        } else {
            // A short cluster, per character as pflag reads it (L2).
            let chars: Vec<char> = v.chars().skip(1).collect();
            for (j, c) in chars.iter().enumerate() {
                if BOOL_SHORT.contains(c) {
                    continue;
                }
                if VALUE_SHORT.contains(c) {
                    if j + 1 == chars.len() {
                        k += 1;
                    }
                } else {
                    unknown = Some(v.to_string());
                }
                break;
            }
        }
    }
    out
}

/// The argument items of `cmd` when its command word (after assignments
/// and keywords) is `helm`.
fn helm_items<'a>(s: &str, cmd: &'a [Word]) -> Option<Vec<Item<'a>>> {
    let mut i = 0;
    while i < cmd.len()
        && (is_assignment(&cmd[i].value) || KEYWORDS.contains(&cmd[i].value.as_str()))
    {
        i += 1;
    }
    (i < cmd.len() && is_helm(&cmd[i].value)).then(|| items(s, &cmd[i + 1..]))
}

/// The positional words of `items`, each with the unknown flag before it.
fn positionals<'a>(items: &[Item<'a>]) -> Vec<(&'a Word, Option<String>)> {
    items
        .iter()
        .filter_map(|it| match it {
            Item::Pos(w, before) => Some((*w, before.clone())),
            _ => None,
        })
        .collect()
}

/// The chart uses of one command (§F.7 steps 1–5).
fn command_uses(s: &str, cmd: &[Word]) -> Vec<ChartUse> {
    let Some(items) = helm_items(s, cmd) else {
        return vec![];
    };
    let pos = positionals(&items);
    let Some((sub, _)) = pos.first() else {
        return vec![];
    };
    let first_chart = match sub.value.as_str() {
        v if SUBCOMMANDS.contains(&v) => 1,
        v if SHOW.contains(&v)
            && pos
                .get(1)
                .is_some_and(|(w, _)| SHOW_SUB.contains(&w.value.as_str())) =>
        {
            2
        }
        _ => return vec![],
    };
    let charts: Vec<&(&Word, Option<String>)> = pos[first_chart..]
        .iter()
        .filter(|(w, _)| w.value.starts_with("oci://"))
        .collect();
    let versions: Vec<Arc<Arg>> = items
        .iter()
        .filter_map(|it| match it {
            Item::Version(a) => Some(Arc::new(a.clone())),
            _ => None,
        })
        .collect();
    let devel = items
        .iter()
        .filter_map(|it| match it {
            Item::Devel(d) => Some(*d),
            _ => None,
        })
        .next_back()
        .unwrap_or(false);
    let bad = items.iter().find_map(|it| match it {
        Item::Bad(why) => Some((*why).to_string()),
        _ => None,
    });
    let problem = if bad.is_some() {
        bad
    } else if versions.len() >= 2 {
        Some("--version given twice".to_string())
    } else if versions.len() == 1 && charts.len() >= 2 {
        Some("several charts share one --version".to_string())
    } else {
        None
    };
    charts
        .into_iter()
        .map(|(w, before)| ChartUse {
            chart: (*w).clone(),
            version: versions.first().cloned(),
            devel,
            problem: before
                .as_ref()
                .map(|f| format!("unknown helm flag {f} before the chart"))
                .or_else(|| problem.clone()),
        })
        .collect()
}

/// Chart uses of every recognized helm command of the script line `s`
/// (§F.7). `s` is the line the script was tokenized from.
pub(crate) fn chart_uses(s: &str, script: &Script) -> Vec<ChartUse> {
    script
        .commands
        .iter()
        .flat_map(|c| command_uses(s, c))
        .collect()
}

/// The literal `oci://` destinations of the recognized `helm push`
/// commands of the script line `s` (no `$`, no backquote; D97).
pub(crate) fn push_destinations(s: &str, script: &Script) -> Vec<String> {
    script
        .commands
        .iter()
        .filter_map(|cmd| helm_items(s, cmd))
        .flat_map(|items| {
            let pos = positionals(&items);
            match pos.split_first() {
                Some(((sub, _), rest)) if sub.value == "push" => rest
                    .iter()
                    .map(|(w, _)| w.value.clone())
                    .filter(|v| v.starts_with("oci://") && !v.contains(['$', '`']))
                    .collect(),
                _ => Vec::new(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tokenize;

    const H: &str = "oci://h.io/c";

    fn uses(text: &str) -> Vec<ChartUse> {
        chart_uses(text, &tokenize(text))
    }

    #[test]
    fn push_destinations_table() {
        let dests = |t: &str| push_destinations(t, &tokenize(t));
        assert_eq!(
            dests("helm push app.tgz oci://h.io/org/built"),
            ["oci://h.io/org/built"]
        );
        assert_eq!(
            dests("X=1 helm push --force app.tgz oci://h.io/a && helm push b.tgz oci://h.io/b"),
            ["oci://h.io/a", "oci://h.io/b"]
        );
        for none in [
            "helm push app.tgz oci://h.io/$ORG/built",
            "helm push app.tgz `x`oci://h.io/a",
            "docker run alpine/helm push app.tgz oci://h.io/a",
            "helm pull oci://h.io/a",
            "helm push app.tgz https://h.io/a",
            "helm push",
        ] {
            assert!(dests(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn recognition_table() {
        let rows: &[(&str, usize)] = &[
            ("helm install r oci://h.io/c", 1),
            ("helm template oci://h.io/c", 1),
            ("helm pull oci://h.io/c --untar", 1),
            ("helm fetch oci://h.io/c", 1),
            ("helm show values oci://h.io/c", 1),
            ("helm inspect chart oci://h.io/c", 1),
            ("helm show oci://h.io/c", 0),
            ("X=1 Y=2 helm install r oci://h.io/c", 1),
            ("if helm pull oci://h.io/c; then echo; fi", 1),
            ("exec /usr/local/bin/helm pull oci://h.io/c", 1),
            ("helm push c.tgz oci://h.io", 0),
            ("docker run alpine/helm pull oci://h.io/c", 0),
            ("echo helm install r oci://h.io/c", 0),
            ("xhelm pull oci://h.io/c", 0),
            ("helm pull -- oci://h.io/c", 1),
            ("helm pull oci://h.io/c oci://h.io/d", 2),
            ("helm install r $CHART", 0),
        ];
        for (text, n) in rows {
            assert_eq!(uses(text).len(), *n, "{text}");
        }
        assert_eq!(uses("helm install r oci://h.io/c")[0].chart.value, H);
        assert_eq!(
            uses("helm pull oci://h.io/c oci://h.io/d")[1].chart.value,
            "oci://h.io/d"
        );
    }

    /// Helm 3.17 flag tables (§F.7); the rows of §G.5-style arity tests.
    const VALUE_CONSUMING: &[&str] = &[
        "-n",
        "--namespace",
        "-f",
        "--set",
        "--values",
        "-o",
        "--timeout",
        "--post-renderer",
        "-d",
        "--kube-context",
    ];
    const NOT_CONSUMING: &[&str] = &[
        "--wait",
        "--atomic",
        "-i",
        "--install",
        "--dry-run",
        "--debug",
        "--untar",
        "--create-namespace",
        "-g",
    ];

    #[test]
    fn flag_arity_table() {
        for f in VALUE_CONSUMING {
            let text = format!("helm install r {f} oci://h.io/v oci://h.io/c");
            let got = uses(&text);
            assert_eq!(got.len(), 1, "{text}");
            assert_eq!(got[0].chart.value, "oci://h.io/c", "{text}");
        }
        for f in NOT_CONSUMING {
            let text = format!("helm install r {f} oci://h.io/c");
            let got = uses(&text);
            assert_eq!(got.len(), 1, "{text}");
            assert_eq!(got[0].chart.value, "oci://h.io/c", "{text}");
        }
    }

    const VALUE_LONG_FLAGS: &[&str] = &[
        "api-versions",
        "burst-limit",
        "ca-file",
        "cert-file",
        "description",
        "destination",
        "history-max",
        "jsonpath",
        "key-file",
        "keyring",
        "kube-apiserver",
        "kube-as-group",
        "kube-as-user",
        "kube-ca-file",
        "kube-context",
        "kube-tls-server-name",
        "kube-token",
        "kube-version",
        "kubeconfig",
        "labels",
        "name-template",
        "namespace",
        "output",
        "output-dir",
        "password",
        "post-renderer",
        "post-renderer-args",
        "qps",
        "registry-config",
        "repo",
        "repository-cache",
        "repository-config",
        "set",
        "set-file",
        "set-json",
        "set-literal",
        "set-string",
        "show-only",
        "timeout",
        "untardir",
        "username",
        "values",
    ];
    const VALUE_SHORT_FLAGS: &[char] = &['a', 'd', 'f', 'l', 'n', 'o', 's'];
    const BOOL_LONG_FLAGS: &[&str] = &[
        "atomic",
        "cleanup-on-fail",
        "create-namespace",
        "debug",
        "dependency-update",
        "devel",
        "disable-openapi-validation",
        "dry-run",
        "enable-dns",
        "force",
        "generate-name",
        "help",
        "hide-notes",
        "hide-secret",
        "include-crds",
        "insecure-skip-tls-verify",
        "install",
        "is-upgrade",
        "kube-insecure-skip-tls-verify",
        "no-hooks",
        "pass-credentials",
        "plain-http",
        "prov",
        "recreate-pods",
        "release-name",
        "render-subchart-notes",
        "replace",
        "reset-then-reuse-values",
        "reset-values",
        "reuse-values",
        "skip-crds",
        "skip-schema-validation",
        "skip-tests",
        "take-ownership",
        "untar",
        "validate",
        "verify",
        "wait",
        "wait-for-jobs",
    ];
    const BOOL_SHORT_FLAGS: &[char] = &['g', 'h', 'i'];

    #[test]
    fn every_value_flag_hides_an_oci_value() {
        for f in VALUE_LONG_FLAGS.iter().filter(|f| **f != "version") {
            let text = format!("helm install r --{f} oci://h.io/x");
            assert!(uses(&text).is_empty(), "{text}");
            let text = format!("helm install r --{f}=v oci://h.io/x");
            assert_eq!(uses(&text).len(), 1, "{text}");
        }
        for c in VALUE_SHORT_FLAGS {
            let text = format!("helm install r -{c} oci://h.io/x");
            assert!(uses(&text).is_empty(), "{text}");
        }
    }

    #[test]
    fn every_bool_flag_keeps_the_chart() {
        for f in BOOL_LONG_FLAGS {
            let text = format!("helm install r --{f} oci://h.io/x");
            let got = uses(&text);
            assert_eq!(got.len(), 1, "{text}");
            assert_eq!(got[0].problem, None, "{text}");
        }
        for c in BOOL_SHORT_FLAGS {
            let text = format!("helm install r -{c} oci://h.io/x");
            let got = uses(&text);
            assert_eq!(got.len(), 1, "{text}");
            assert_eq!(got[0].problem, None, "{text}");
        }
    }

    #[test]
    fn unknown_flag_before_chart() {
        let got = uses("helm install r --frobnicate oci://h.io/x");
        assert_eq!(
            got[0].problem.as_deref(),
            Some("unknown helm flag --frobnicate before the chart")
        );
        assert_eq!(
            uses("helm install r --frobnicate=1 oci://h.io/x")[0].problem,
            None
        );
        assert_eq!(
            uses("helm install --frobnicate r oci://h.io/x")[0].problem,
            None
        );
    }

    #[test]
    fn global_flags_before_subcommand() {
        assert_eq!(uses("helm -n ns install r oci://h.io/x").len(), 1);
        assert_eq!(
            uses("helm --kube-context c upgrade --install r oci://h.io/x").len(),
            1
        );
    }

    #[test]
    fn short_cluster_table() {
        let got = uses("helm upgrade -in prod r oci://h.io/x");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].chart.value, "oci://h.io/x");
        let got = uses("helm install -if oci://h.io/v r oci://h.io/c");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].chart.value, "oci://h.io/c");
        assert_eq!(uses("helm install -nprod r oci://h.io/x").len(), 1);
        let got = uses("helm install r -iz oci://h.io/x");
        assert_eq!(
            got[0].problem.as_deref(),
            Some("unknown helm flag -iz before the chart")
        );
    }

    #[test]
    fn version_table() {
        let r2 = uses("helm upgrade --install r oci://h.io/c --version 1.0.0");
        assert_eq!(r2.len(), 1);
        assert_eq!(
            r2[0].version.as_ref().map(|v| v.value.as_str()),
            Some("1.0.0"),
            "R2"
        );
        assert_eq!(r2[0].problem, None, "R2");

        let text = "helm install r oci://h.io/c --version=1.0.0";
        let r17 = uses(text);
        let v = r17[0].version.as_ref().expect("R17 version");
        assert_eq!(
            (v.value.as_str(), &text[v.start..v.end]),
            ("1.0.0", "1.0.0"),
            "R17"
        );

        let r18 = uses("helm install r oci://h.io/c --version 1 --version 2");
        assert_eq!(r18.len(), 1, "R18");
        assert_eq!(
            r18[0].problem.as_deref(),
            Some("--version given twice"),
            "R18"
        );

        let r19 = uses("helm pull oci://h.io/c oci://h.io/d --version 1");
        assert_eq!(r19.len(), 2, "R19");
        for u in &r19 {
            assert_eq!(
                u.problem.as_deref(),
                Some("several charts share one --version"),
                "R19"
            );
        }

        let r21 = uses("helm install r --devel oci://h.io/c");
        assert!(r21[0].devel, "R21");
        assert!(
            uses("helm install r --devel=true oci://h.io/c")[0].devel,
            "R23"
        );
        assert!(
            !uses("helm install r --devel=false oci://h.io/c")[0].devel,
            "R24"
        );
    }

    fn problem_of(text: &str) -> Option<String> {
        let got = uses(text);
        assert_eq!(got.len(), 1, "{text}");
        got[0].problem.clone()
    }

    #[test]
    fn version_spellings() {
        // M2: the value span is only taken from a literal `--version=` prefix.
        let text = "helm install r oci://h.io/c --version=1.0.0";
        let v = uses(text)[0].version.clone().expect("version");
        assert_eq!(
            (v.value.as_str(), &text[v.start..v.end]),
            ("1.0.0", "1.0.0")
        );
        let text = "helm install r oci://h.io/c --version='1.0.0'";
        let v = uses(text)[0].version.clone().expect("quoted value");
        assert_eq!(&text[v.start..v.end], "'1.0.0'");
        assert_eq!(v.value, "1.0.0");
        assert_eq!(v.shape, Shape::Quoted);
        for text in [
            "helm install r oci://h.io/c \"--version=1.0.0\"",
            "helm install r oci://h.io/c \\--version=1.0.0",
            "helm install r oci://h.io/c --'version'=1.0.0",
            "helm install r oci://h.io/c --ver\\sion=1.0.0",
        ] {
            let got = uses(text);
            assert_eq!(got.len(), 1, "{text}");
            assert_eq!(got[0].version, None, "{text}");
            assert_eq!(
                got[0].problem.as_deref(),
                Some("unsupported --version spelling"),
                "{text}"
            );
        }
        // An empty value and a missing value are problems, not empty args.
        for text in [
            "helm install r oci://h.io/c --version=",
            "helm install r oci://h.io/c --version=''",
            "helm install r oci://h.io/c --version",
        ] {
            let got = uses(text);
            assert_eq!(got.len(), 1, "{text}");
            assert_eq!(got[0].version, None, "{text}");
            assert_eq!(
                got[0].problem.as_deref(),
                Some("--version without a value"),
                "{text}"
            );
        }
        assert_eq!(
            problem_of("helm install r --devel=maybe oci://h.io/c").as_deref(),
            Some("invalid --devel value")
        );
    }

    #[test]
    fn redirected_word_is_no_chart() {
        for text in [
            "helm pull > \\\n oci://h.io/c",
            "helm pull >\\\r\noci://h.io/c",
            "helm pull > oci://h.io/c",
            "helm pull >> oci://h.io/c",
            "helm pull 2> oci://h.io/c",
            "helm pull &> oci://h.io/c",
            "helm pull &>> oci://h.io/c",
            "helm pull >| oci://h.io/c",
            "helm pull <& oci://h.io/c",
            "helm pull < oci://h.io/c",
            "helm pull <<< oci://h.io/c",
            "helm pull <<EOF oci://h.io/c",
        ] {
            assert!(uses(text).is_empty(), "{text}");
        }
        assert_eq!(uses("helm pull 2>/dev/null oci://h.io/c").len(), 1);
    }

    #[test]
    fn keywords_before_helm() {
        let keywords = [
            "!", "{", "if", "then", "elif", "else", "do", "while", "until", "time", "exec",
            "command", "nohup",
        ];
        assert_eq!(keywords.len(), KEYWORDS.len());
        for k in keywords {
            let text = format!("{k} helm pull oci://h.io/c");
            assert_eq!(uses(&text).len(), 1, "{text}");
        }
        for k in ["nohup", "time", "command", "exec"] {
            let text = format!("{k} X=1 helm pull oci://h.io/c");
            assert_eq!(uses(&text).len(), 1, "{text}");
        }
        assert!(uses("sudo helm pull oci://h.io/c").is_empty());
        assert!(uses("foo if helm pull oci://h.io/c").is_empty());
    }

    #[test]
    fn devel_last_wins() {
        assert!(uses("helm pull oci://h.io/c --devel=false --devel")[0].devel);
        assert!(!uses("helm pull oci://h.io/c --devel --devel=false")[0].devel);
        assert!(!uses("helm pull oci://h.io/c --devel=0 --devel=F")[0].devel);
        for b in BOOL_TRUE {
            let text = format!("helm pull oci://h.io/c --devel={b}");
            assert!(uses(&text)[0].devel, "{text}");
        }
        for b in BOOL_FALSE {
            let text = format!("helm pull oci://h.io/c --devel={b}");
            assert!(!uses(&text)[0].devel, "{text}");
            assert_eq!(uses(&text)[0].problem, None, "{text}");
        }
        assert!(!uses("helm pull oci://h.io/c")[0].devel);
    }

    #[test]
    fn show_subcommands() {
        for sub in SHOW_SUB {
            for show in SHOW {
                let text = format!("helm {show} {sub} oci://h.io/c");
                assert_eq!(uses(&text).len(), 1, "{text}");
            }
        }
        assert!(uses("helm show other oci://h.io/c").is_empty());
        assert!(uses("helm show all").is_empty());
    }

    #[test]
    fn short_cluster_last_value_consumes() {
        // The value is the rest of the cluster; only a trailing value flag
        // takes the next word.
        let got = uses("helm install -nprod oci://h.io/c");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].chart.value, "oci://h.io/c");
        assert_eq!(uses("helm install r -n oci://h.io/c oci://h.io/d").len(), 1);
        assert_eq!(
            uses("helm install r -gn oci://h.io/c oci://h.io/d").len(),
            1
        );
        assert!(uses("helm install r -in oci://h.io/c").is_empty());
        assert_eq!(uses("helm install r -ginprod oci://h.io/c").len(), 1);
    }

    #[test]
    fn flag_tables_are_disjoint_and_complete() {
        for f in VALUE_LONG {
            assert!(!BOOL_LONG.contains(f), "{f}");
        }
        for c in VALUE_SHORT {
            assert!(!BOOL_SHORT.contains(c), "{c}");
        }
        // The production tables hold exactly the tested ones (+ `version`).
        let mut prod: Vec<&str> = VALUE_LONG
            .iter()
            .copied()
            .filter(|f| *f != "version")
            .collect();
        prod.sort_unstable();
        let mut test: Vec<&str> = VALUE_LONG_FLAGS.to_vec();
        test.sort_unstable();
        assert_eq!(prod, test);
        assert_eq!(BOOL_LONG, BOOL_LONG_FLAGS);
        assert_eq!(VALUE_SHORT, VALUE_SHORT_FLAGS);
        assert_eq!(BOOL_SHORT, BOOL_SHORT_FLAGS);
    }

    #[test]
    fn not_a_chart_table() {
        let rows = [
            "echo 'helm pull oci://h.io/c'",
            "'helm pull oci://h.io/c'",
            "\"helm pull oci://h.io/c\"",
            "# helm pull oci://h.io/c",
            "echo x # helm pull oci://h.io/c",
            "x=$(helm pull oci://h.io/c)",
            "echo $(helm pull oci://h.io/c)",
            "echo \"$(helm pull oci://h.io/c)\"",
            "echo `helm pull oci://h.io/c`",
            "cat <<EOF\nhelm pull oci://h.io/c\nEOF",
            "cat <<-EOF\n\thelm pull oci://h.io/c\nEOF",
            "helm pull ${R}oci://h.io/c",
            "helm pull `echo oci://h.io/c`",
            "helm pull \"$(echo oci://h.io/c)\"",
            "helm pull xoci://h.io/c",
            "helm pull https://h.io/c",
            "helm pull; oci://h.io/c",
            "helm pull & oci://h.io/c",
            "helm pull | oci://h.io/c",
            "helm pull && oci://h.io/c",
            "helm repo add n oci://h.io/c",
            "helm registry login oci://h.io",
            "helm dependency update oci://h.io/c",
            "helm lint oci://h.io/c",
            "helm push c.tgz oci://h.io/c",
            "helm pull",
            "helm",
            "helm show values",
            "helm install r --set a=oci://h.io/c",
            "helm install r --set oci://h.io/c",
            "helm install r -f oci://h.io/c",
            "helm install r --repo oci://h.io/c",
            "helm install r --version oci://h.io/c",
            "helm install r --kube-context oci://h.io/c",
            "helm install r --post-renderer-args oci://h.io/c",
            "helm install r -n oci://h.io/c",
            "helm install r -in oci://h.io/c",
            "if true; then oci://h.io/c; fi",
            "docker run alpine/helm pull oci://h.io/c",
            "echo helm pull oci://h.io/c",
            "oci://h.io/c helm pull",
            "kubectl helm pull oci://h.io/c",
        ];
        for text in rows {
            assert!(uses(text).is_empty(), "{text:?}");
        }
        // The same command written plainly is a chart use.
        assert_eq!(uses("helm install r oci://h.io/c").len(), 1);
    }

    #[test]
    fn adversarial_nesting_yields_no_plain_chart() {
        const N: usize = 100_000;
        for tail in ["${".repeat(N), "\"$(".repeat(N), "$(".repeat(N)] {
            let text = format!("helm pull oci://h.io/c{tail}");
            for u in uses(&text) {
                assert_eq!(u.chart.shape, Shape::Complex);
            }
            let text = format!("helm pull {tail} oci://h.io/c");
            assert!(uses(&text).is_empty());
        }
    }
}
