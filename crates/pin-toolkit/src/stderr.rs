//! The stderr of a run after the debug lines (P §10.3, D221, D235): the
//! diagnostics settled once, filtered by the output level and rendered in
//! one place.

use pin_core::diag::{Diagnostic, Diagnostics, Level, Severity, WarnClass, line, summary_block};
use pin_core::report::{Notice, Report};
use pin_core::run::TrustLine;
use pin_core::term::escape;

use crate::cli::Cli;

/// The level before any config was folded (D225): `--debug`, `-q` and `-v`
/// as the command line says, else default. Used by the modes that fold no
/// config and by a fatal error before the fold.
pub fn early_level(cli: &Cli) -> Level {
    if cli.opts.debug {
        Level::Debug
    } else if cli.opts.quiet {
        Level::Quiet
    } else if cli.opts.verbose {
        Level::Verbose
    } else {
        Level::Default
    }
}

/// Moved-tag notices (D81, P §17), in report order: a row with a warn
/// notice is a warning (class moved), one with a quiet notice a note, both
/// at the row's file and line with the row's reason as text. Stdout never
/// depends on them.
pub fn moved(report: &Report, diag: &Diagnostics) {
    for r in &report.results {
        let Some(reason) = &r.reason else { continue };
        let (file, line) = (Some(r.file.clone()), Some(r.line));
        match r.notice {
            Notice::Warn => diag.warn(WarnClass::Moved, file, line, reason.clone()),
            Notice::Quiet => diag.note(file, line, reason.clone()),
            Notice::Plain => {}
        }
    }
}

/// VD68 (PT-V13): one note `<file>:<line>: $NAME not resolved (<reason>)`
/// per variable note of the run, the name escaped, the reason the use's
/// row reason verbatim; notes show at `verbose` and above only.
pub fn var_notes(report: &Report, diag: &Diagnostics) {
    for n in &report.var_notes {
        let text = format!("${} not resolved ({})", escape(&n.name), n.reason);
        diag.note(Some(n.file.clone()), Some(n.line), text);
    }
}

/// D197 (P §11.2, PD50): a project's trust lines: an unknown own registry
/// path that matters is a warning (class trust), the others are notes.
pub fn trust(display: &str, lines: Vec<TrustLine>, diag: &Diagnostics) {
    for line in lines {
        match line {
            TrustLine::Unknown { reason, warn: true } => {
                let text = format!(
                    "own registry path of {display} unknown ({reason}); only \
                     trusted-registries count"
                );
                diag.warn(WarnClass::Trust, None, None, text);
            }
            TrustLine::Unknown { reason, .. } => {
                diag.note(
                    None,
                    None,
                    format!("own registry path of {display} unknown ({reason})"),
                );
            }
            TrustLine::Known { path, from } => {
                let text = format!("own registry path of {display}: {path} (from {from})");
                diag.note(None, None, text);
            }
        }
    }
}

/// The stderr text after the debug lines: notes (at `verbose` and above),
/// the error lines `errors`, then (at `default` and above) the warnings.
/// With the `summary` switch on and a `report` (a run), the warnings come
/// inside the end-of-run block, after its class lines, or not at all when
/// there is nothing to report (P §10.3, §10.6; D221–D223, D226).
pub fn tail(
    settled: &[Diagnostic],
    errors: &str,
    report: Option<&Report>,
    level: Level,
    summary: bool,
) -> String {
    let shown = |severity| {
        let wanted = move |d: &&Diagnostic| d.severity == severity && level.shows(severity);
        settled.iter().filter(wanted)
    };
    let mut out: String = shown(Severity::Note).map(line).collect();
    out.push_str(errors);
    let warnings: Vec<&Diagnostic> = shown(Severity::Warning).collect();
    match report.filter(|_| summary && level >= Level::Default) {
        Some(r) => out.push_str(&summary_block(
            &r.results,
            &warnings,
            level.all_sites(),
            &r.orphans,
        )),
        None => out.extend(warnings.into_iter().map(line)),
    }
    out
}

#[cfg(test)]
mod tests {
    use pin_core::diag::{Diagnostics, WarnClass, settle};

    use super::*;

    /// A warning, a note and an error line, whatever the push order.
    fn parts() -> Vec<Diagnostic> {
        let d = Diagnostics::default();
        d.warn(WarnClass::Config, None, None, "w");
        d.note(None, None, "n");
        settle(d.take())
    }

    /// Quiet: the error lines only; default: errors then warnings;
    /// verbose and debug: notes, errors, warnings in that order.
    #[test]
    fn tail_filters_by_level() {
        let errors = "pin-toolkit: a.yml: e\n";
        let (w, n) = ("pin-toolkit: warning: w\n", "pin-toolkit: note: n\n");
        let at = |level| tail(&parts(), errors, None, level, true);
        assert_eq!(at(Level::Quiet), errors);
        assert_eq!(at(Level::Default), format!("{errors}{w}"));
        assert_eq!(at(Level::Verbose), format!("{n}{errors}{w}"));
        assert_eq!(at(Level::Debug), format!("{n}{errors}{w}"));
    }
}
