//! The row of a chart dependency: what needs no request first, then the
//! version Helm would take.

use pin_core::plugin::{Finding, Source};
use pin_core::policy::{Location, Style, Where};
use pin_core::report::{ReasonClass, Skip, Status};
use pin_core::run::Ctx;

use crate::deps::{DepTarget, Repo, is_exact};
use crate::{CHART_DEPENDENCY, ID, finding};

pub(crate) async fn resolve(ctx: &Ctx, src: &Source<'_>, t: &DepTarget) -> Finding {
    let row = |line, old| finding(CHART_DEPENDENCY, line, &t.reference(), old);
    let (line, start, end, name, repo, constraint) = match t {
        DepTarget::Skip {
            line, old, reason, ..
        } => return row(*line, old).skipped(Skip::new(ReasonClass::Policy, reason.clone())),
        DepTarget::Dep {
            line,
            start,
            end,
            name,
            repo,
            constraint,
            ..
        } => (*line, *start, *end, name, repo, constraint),
    };
    let mut f = row(line, &src.text[start..end]);
    let location = match repo {
        Repo::Index(url) => Location::helm_chart(url, name),
        Repo::Oci(c) => Location::chart(c),
    };
    let d = ctx
        .decide_at(
            (&src.display, line),
            ID,
            CHART_DEPENDENCY,
            Where::Literal,
            Some(&location),
        )
        .await;
    if d.style == Style::Off {
        let why = format!("pinning off by {}", d.rule);
        return f.skipped(Skip::new(ReasonClass::Off, why));
    }
    if is_exact(repo, constraint) {
        f.status = Status::Ok;
        return f;
    }
    f.unresolved(Skip::new(ReasonClass::Error, "internal: not resolved yet"))
}
