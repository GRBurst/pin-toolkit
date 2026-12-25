//! The row of a chart dependency: what needs no request first, then the
//! version Helm would take.

use std::borrow::Cow;
use std::path::Path;

use pin_core::edit::{Splice, requote, trailing_comment};
use pin_core::oci::chart::chart_versions;
use pin_core::plugin::{Finding, Source};
use pin_core::policy::{Location, Style, Where};
use pin_core::report::{ReasonClass, Skip, Status};
use pin_core::run::{Ctx, UpdatePolicy};
use pin_core::ver::semver::{Bump, Dated, Version, highest_match, pick_update};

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
    let change = match dep.current() {
        None => pin(ctx, src, dep).await.map(Some),
        Some(v) if d.update.enabled => update(ctx, dep, &v, &d.update).await,
        Some(_) => Ok(None),
    };
    let (status, version, comment) = match change {
        Ok(Some(change)) => change,
        Ok(None) => {
            f.status = Status::Ok;
            return f;
        }
        Err(e) if e.class == ReasonClass::Policy => return f.skipped(e),
        Err(e) => return f.unresolved(e),
    };
    if !version.is_full() {
        // Helm would read it as a range
        return f.unresolved(error("index version is not N.N.N"));
    }
    let token = requote(&f.old, version.as_str());
    f.status = status;
    f.edits = vec![Splice::replace(dep.start, dep.end, token.clone())];
    f.edits.extend(comment);
    f.new = Some(token);
    f.follow_up = Some(follow_up(&src.display));
    f
}

/// The command that brings `Chart.lock` in line with the edited file
/// `display`. People paste it, so the directory is quoted for the shell
/// (D745).
fn follow_up(display: &str) -> String {
    let dir = Path::new(display).parent().and_then(Path::to_str);
    let dir = match dir.unwrap_or_default() {
        "" => ".".to_string(),
        option if option.starts_with('-') => format!("./{option}"),
        dir => dir.to_string(),
    };
    let plain = |c: char| c.is_ascii_alphanumeric() || "._/@+-".contains(c);
    let dir = match dir.chars().all(plain) {
        true => dir,
        false => format!("'{}'", dir.replace('\'', r"'\''")),
    };
    format!("helm dependency update {dir}")
}

fn error(text: impl Into<Cow<'static, str>>) -> Skip {
    Skip::new(ReasonClass::Error, text)
}

/// The new version, and the comment to add.
type Change = (Status, Version, Option<Splice>);

/// The version Helm takes for a range; a comment keeps the range.
async fn pin(ctx: &Ctx, src: &Source<'_>, dep: &Dep) -> Result<Change, Skip> {
    let range = dep.constraint.as_str();
    let versions = versions(ctx, dep).await?;
    let version = highest_match(&dep.constraint, &versions)
        .ok_or_else(|| error(format!("no version of {} matches {range}", dep.name)))?;
    let comment = trailing_comment(src.text, &src.lines, dep.line, dep.end, range)
        .ok_or_else(|| error("internal: no place for the comment"))?;
    Ok((Status::Pinned, version.clone(), Some(comment)))
}

/// `--update`: a newer version than `current`, if there is one. The line
/// keeps its comment.
async fn update(
    ctx: &Ctx,
    dep: &Dep,
    current: &Version,
    u: &UpdatePolicy,
) -> Result<Option<Change>, Skip> {
    let versions = versions(ctx, dep).await?;
    let host = match &dep.repo {
        Repo::Index(url) => url.host_key(),
        Repo::Oci(c) => c.host.clone(),
    };
    let range = dep.recorded.as_ref();
    match pick_update(current, range, &versions, u, ctx.now_unix, &host) {
        Bump::Keep => Ok(None),
        Bump::To(version) => Ok(Some((Status::Updated, version, None))),
        Bump::Blocked(why) => Err(Skip::new(ReasonClass::Policy, why)),
    }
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
