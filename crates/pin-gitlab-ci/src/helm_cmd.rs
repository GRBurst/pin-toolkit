//! Recognition of `helm` chart commands in script lines (M7 §F.7). Options
//! of the commands are read with the Helm flag tables (T15).

use crate::shell::{Script, Shape, Word};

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
    pub version: Option<Arg>,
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

/// The positional words of a helm command's arguments. Every option is
/// boolean for now (T13); `--` ends the options.
fn positionals(rest: &[Word]) -> Vec<&Word> {
    let mut out = Vec::new();
    let mut only = false;
    for w in rest {
        let v = w.value.as_str();
        if !only && v == "--" {
            only = true;
        } else if only || !is_flag(v) {
            out.push(w);
        }
    }
    out
}

/// The chart uses of one command (§F.7 steps 1–3).
fn command_uses(cmd: &[Word]) -> Vec<ChartUse> {
    let mut i = 0;
    while i < cmd.len()
        && (is_assignment(&cmd[i].value) || KEYWORDS.contains(&cmd[i].value.as_str()))
    {
        i += 1;
    }
    if i >= cmd.len() || !is_helm(&cmd[i].value) {
        return vec![];
    }
    let pos = positionals(&cmd[i + 1..]);
    let Some(sub) = pos.first() else {
        return vec![];
    };
    let first_chart = match sub.value.as_str() {
        v if SUBCOMMANDS.contains(&v) => 1,
        v if SHOW.contains(&v) && pos.get(1).is_some_and(|w| SHOW_SUB.contains(&w.value.as_str())) => 2,
        _ => return vec![],
    };
    pos[first_chart..]
        .iter()
        .filter(|w| w.value.starts_with("oci://"))
        .map(|w| ChartUse {
            chart: (*w).clone(),
            version: None,
            devel: false,
            problem: None,
        })
        .collect()
}

/// Chart uses of every recognized helm command of the script line `s`
/// (§F.7). `s` is the line the script was tokenized from.
pub(crate) fn chart_uses(_s: &str, script: &Script) -> Vec<ChartUse> {
    script.commands.iter().flat_map(|c| command_uses(c)).collect()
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
        assert_eq!(uses("helm pull oci://h.io/c oci://h.io/d")[1].chart.value, "oci://h.io/d");
    }
}
