//! The row of a chart dependency: what needs no request first, then the
//! version Helm would take.

use std::borrow::Cow;

use pin_core::edit::{Splice, requote, trailing_comment};
use pin_core::oci::chart::chart_versions;
use pin_core::plugin::{Finding, Source};
use pin_core::policy::{Location, Style, Where};
use pin_core::report::{ReasonClass, Skip, Status};
use pin_core::run::Ctx;
use pin_core::ver::semver::{Dated, highest_match};

use crate::deps::{Dep, DepTarget, Repo};
use crate::{CHART_DEPENDENCY, ID, finding};

pub(crate) async fn resolve(ctx: &Ctx, src: &Source<'_>, t: &DepTarget) -> Finding {
    let row = |line, old| finding(CHART_DEPENDENCY, line, &t.reference(), old);
    let dep = match t {
        DepTarget::Skip {
            line, old, reason, ..
        } => return row(*line, old).skipped(Skip::new(ReasonClass::Policy, reason.clone())),
        DepTarget::Dep(dep) => dep,
    };
    let mut f = row(dep.line, &src.text[dep.start..dep.end]);
    let location = match &dep.repo {
        Repo::Index(url) => Location::helm_chart(url, &dep.name),
        Repo::Oci(c) => Location::chart(c),
    };
    let at = (src.display.as_str(), dep.line);
    let d = ctx
        .decide_at(at, ID, CHART_DEPENDENCY, Where::Literal, Some(&location))
        .await;
    if d.style == Style::Off {
        let why = format!("pinning off by {}", d.rule);
        return f.skipped(Skip::new(ReasonClass::Off, why));
    }
    if dep.is_exact() {
        f.status = Status::Ok;
        return f;
    }
    match pin(ctx, src, dep).await {
        Ok((token, edits)) => {
            f.status = Status::Pinned;
            f.new = Some(token);
            f.edits = edits;
            f
        }
        Err(e) => f.unresolved(e),
    }
}

fn error(text: impl Into<Cow<'static, str>>) -> Skip {
    Skip::new(ReasonClass::Error, text)
}

/// The version of a range as the new token, and the edits that write it and
/// keep the range as a comment.
async fn pin(ctx: &Ctx, src: &Source<'_>, dep: &Dep) -> Result<(String, Vec<Splice>), Skip> {
    let range = dep.constraint.as_str();
    let versions = versions(ctx, dep).await?;
    let version = highest_match(&dep.constraint, &versions)
        .ok_or_else(|| error(format!("no version of {} matches {range}", dep.name)))?;
    if !version.is_full() {
        // Helm would read it as a range
        return Err(error("index version is not N.N.N"));
    }
    let token = requote(&src.text[dep.start..dep.end], version.as_str());
    let comment = trailing_comment(src.text, &src.lines, dep.line, dep.end, range)
        .ok_or_else(|| error("internal: no place for the comment"))?;
    let edit = Splice::replace(dep.start, dep.end, token.clone());
    Ok((token, vec![edit, comment]))
}

/// The versions Helm chooses from.
async fn versions(ctx: &Ctx, dep: &Dep) -> Result<Vec<Dated>, Skip> {
    let versions = match &dep.repo {
        Repo::Index(url) => ctx.helm_versions(url, &dep.name).await.map_err(error)?,
        Repo::Oci(c) => {
            let tags = ctx.oci_tags(&c.image_ref(None)).await;
            let tags = tags.map_err(|e| error(format!("tag list: {e}")))?;
            // a registry's tag list has no dates
            let versions = chart_versions(&tags).into_iter();
            versions.map(|v| (v, None)).collect()
        }
    };
    Ok(Dated::list(&versions))
}
