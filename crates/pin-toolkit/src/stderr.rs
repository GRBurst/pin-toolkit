//! The stderr of a run after the debug lines (P §10.3, D221, D235): the
//! diagnostics settled once, filtered by the output level and rendered in
//! one place.

use pin_core::diag::{Diagnostic, Level, Severity, line};
use pin_core::report::Report;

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

/// The stderr text after the debug lines: notes (at `verbose` and above),
/// the error lines `errors`, then the warnings (at `default` and above).
/// `report` and `summary` are for the end-of-run block (T26b).
pub fn tail(
    settled: &[Diagnostic],
    errors: &str,
    _report: Option<&Report>,
    level: Level,
    _summary: bool,
) -> String {
    let shown = |severity| {
        let wanted = move |d: &&Diagnostic| d.severity == severity && level.shows(severity);
        settled.iter().filter(wanted).map(line)
    };
    let mut out: String = shown(Severity::Note).collect();
    out.push_str(errors);
    out.extend(shown(Severity::Warning));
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
