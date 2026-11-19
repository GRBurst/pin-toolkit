//! Recognition of `helm` chart commands in script lines (M7 §F.7). Options
//! of the commands are read with the Helm flag tables (T15).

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

/// `ParseBool` (pflag) true and false spellings for `--devel=B` (L3).
const BOOL_TRUE: &[&str] = &["1", "t", "T", "true", "TRUE", "True"];
const BOOL_FALSE: &[&str] = &["0", "f", "F", "false", "FALSE", "False"];

/// One argument word of a helm command, in order.
enum Item<'a> {
    Pos(&'a Word),
    Version(Arg),
    Devel(bool),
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

/// The arguments of a helm command (`--` ends the options). Options are
/// boolean except `--version` (T14; the full table is T15); `--devel=B` with
/// an unknown B is a self-contained unknown flag.
fn items<'a>(s: &str, rest: &'a [Word]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    let mut only = false;
    let mut k = 0;
    while k < rest.len() {
        let w = &rest[k];
        k += 1;
        let v = w.value.as_str();
        if only || !is_flag(v) {
            out.push(Item::Pos(w));
        } else if v == "--" {
            only = true;
        } else if let Some(name) = v.strip_prefix("--version") {
            if name.starts_with('=') {
                let start = w.start + "--version=".len();
                out.push(Item::Version(value_arg(s, start, w.end)));
            } else if name.is_empty()
                && let Some(next) = rest.get(k)
            {
                k += 1;
                out.push(Item::Version(Arg {
                    value: next.value.clone(),
                    start: next.start,
                    end: next.end,
                    shape: next.shape,
                }));
            }
        } else if let Some(rest_name) = v.strip_prefix("--devel") {
            match rest_name.strip_prefix('=') {
                None if rest_name.is_empty() => out.push(Item::Devel(true)),
                Some(b) if BOOL_TRUE.contains(&b) => out.push(Item::Devel(true)),
                Some(b) if BOOL_FALSE.contains(&b) => out.push(Item::Devel(false)),
                _ => {}
            }
        }
    }
    out
}

/// The chart uses of one command (§F.7 steps 1–5).
fn command_uses(s: &str, cmd: &[Word]) -> Vec<ChartUse> {
    let mut i = 0;
    while i < cmd.len()
        && (is_assignment(&cmd[i].value) || KEYWORDS.contains(&cmd[i].value.as_str()))
    {
        i += 1;
    }
    if i >= cmd.len() || !is_helm(&cmd[i].value) {
        return vec![];
    }
    let items = items(s, &cmd[i + 1..]);
    let pos: Vec<&Word> = items
        .iter()
        .filter_map(|it| match it {
            Item::Pos(w) => Some(*w),
            _ => None,
        })
        .collect();
    let Some(sub) = pos.first() else {
        return vec![];
    };
    let first_chart = match sub.value.as_str() {
        v if SUBCOMMANDS.contains(&v) => 1,
        v if SHOW.contains(&v) && pos.get(1).is_some_and(|w| SHOW_SUB.contains(&w.value.as_str())) => 2,
        _ => return vec![],
    };
    let charts: Vec<&Word> = pos[first_chart..]
        .iter()
        .copied()
        .filter(|w| w.value.starts_with("oci://"))
        .collect();
    let versions: Vec<Arg> = items
        .iter()
        .filter_map(|it| match it {
            Item::Version(a) => Some(a.clone()),
            _ => None,
        })
        .collect();
    let devel = items
        .iter()
        .filter_map(|it| match it {
            Item::Devel(d) => Some(*d),
            _ => None,
        })
        .last()
        .unwrap_or(false);
    let problem = if versions.len() >= 2 {
        Some("--version given twice".to_string())
    } else if versions.len() == 1 && charts.len() >= 2 {
        Some("several charts share one --version".to_string())
    } else {
        None
    };
    charts
        .into_iter()
        .map(|w| ChartUse {
            chart: w.clone(),
            version: versions.first().cloned(),
            devel,
            problem: problem.clone(),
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

    #[test]
    fn version_table() {
        let r2 = uses("helm upgrade --install r oci://h.io/c --version 1.0.0");
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].version.as_ref().map(|v| v.value.as_str()), Some("1.0.0"), "R2");
        assert_eq!(r2[0].problem, None, "R2");

        let text = "helm install r oci://h.io/c --version=1.0.0";
        let r17 = uses(text);
        let v = r17[0].version.as_ref().expect("R17 version");
        assert_eq!((v.value.as_str(), &text[v.start..v.end]), ("1.0.0", "1.0.0"), "R17");

        let r18 = uses("helm install r oci://h.io/c --version 1 --version 2");
        assert_eq!(r18.len(), 1, "R18");
        assert_eq!(r18[0].problem.as_deref(), Some("--version given twice"), "R18");

        let r19 = uses("helm pull oci://h.io/c oci://h.io/d --version 1");
        assert_eq!(r19.len(), 2, "R19");
        for u in &r19 {
            assert_eq!(u.problem.as_deref(), Some("several charts share one --version"), "R19");
        }

        let r21 = uses("helm install r --devel oci://h.io/c");
        assert!(r21[0].devel, "R21");
        assert!(uses("helm install r --devel=true oci://h.io/c")[0].devel, "R23");
        assert!(!uses("helm install r --devel=false oci://h.io/c")[0].devel, "R24");
    }
}
