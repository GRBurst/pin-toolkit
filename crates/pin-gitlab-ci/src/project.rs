//! The project model of this plugin (V §5.3): facts and inputs from the
//! `ProjectEnv`, one parse per use, and the claim join with the per-file
//! targets.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use pin_core::files::ProjectFiles;
use pin_core::oci::ImageRef;
use pin_core::origin::{Composed, DefId, Failed, FileId, Part, Project, Site, Use};
use pin_core::plugin::{NO_POLICY, ProjectEnv, ScanError, Selection};
use pin_core::policy::Location;
use pin_core::report::{ReasonClass, Skip};
use pin_core::yaml::{ScanOpts, scan};

use crate::discover::{ComponentParts, PinTarget, discover_with, parse_component_ref};
use crate::pipeline::entries::duplicate_entries;
use crate::pipeline::{Inputs, NoMatch, Target, budget, evaluate_within, over};
use crate::predefined::{self, Facts};
use crate::{COMPONENT, INCLUDE, target_kind};

/// What `parse_use` makes of a use's value (V §5.3, D351).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// An `image:` or `services:` reference.
    Image(ImageRef),
    /// A `component:` reference (top-level or include item).
    Component(ComponentParts),
    /// An include's `project` and `ref`; the host is the project's primary
    /// GitLab host (VD63: the request host is the location host).
    Include {
        host: String,
        project: String,
        reference: String,
    },
}

/// The parse of one use (VD63): the composed value, read by the kind of its
/// target. `Err` is the reason the use is skipped with.
pub(crate) fn parse_use(u: &Use<PinTarget>, text: &str, env: &ProjectEnv) -> Result<Parsed, Skip> {
    match &u.target {
        PinTarget::Image { .. } => ImageRef::parse(text)
            .map(Parsed::Image)
            .map_err(|_| unparseable()),
        PinTarget::Component { .. } => parse_component_ref(text)
            .map(Parsed::Component)
            .ok_or_else(unparseable),
        PinTarget::IncludeRef { .. } => {
            let (project, reference) = include_parts(u).ok_or_else(|| {
                Skip::new(ReasonClass::Error, "internal: include value without a ref")
            })?;
            Ok(Parsed::Include {
                host: env.gitlab_primary.clone(),
                project,
                reference,
            })
        }
        _ => Err(Skip::new(ReasonClass::Error, NO_POLICY)),
    }
}

/// Where a parsed use is looked up (VD63): the request host is the host
/// [`artifact`] names.
pub(crate) fn location(p: &Parsed) -> Option<Location> {
    Some(match p {
        Parsed::Image(r) => Location::image(r),
        Parsed::Component(c) => Location::project(&c.host, &c.project),
        Parsed::Include { host, project, .. } => Location::project(host, project),
    })
}

/// The artifact identity of rule 1 (D352): the registry or project path with
/// the version, so `alpine:3.20` and `docker.io/library/alpine:3.20` match.
pub(crate) fn artifact(p: &Parsed) -> Option<String> {
    let loc = location(p)?;
    let host = authority(&loc);
    Some(match p {
        Parsed::Image(r) => format!(
            "{host}/{}:{}@{}",
            loc.path,
            r.tag.as_deref().unwrap_or_default(),
            r.digest.as_deref().unwrap_or_default()
        ),
        Parsed::Component(c) => format!("{host}/{}/{}@{}", loc.path, c.name, c.version),
        Parsed::Include { reference, .. } => format!("{host}/{}@{reference}", loc.path),
    })
}

/// The `host[:port]` of a location, as the artifact spells it.
fn authority(loc: &Location) -> String {
    match loc.port {
        Some(port) => format!("{}:{port}", loc.host),
        None => loc.host.clone(),
    }
}

/// The per-file reason of an unparseable reference (policy.rs, decide.rs).
fn unparseable() -> Skip {
    Skip::new(ReasonClass::Policy, "unparseable reference")
}

/// The project and the ref of an include's composed value: split at the
/// computed `@` that `compose_pair` inserts, never at a text `@` (a ref may
/// contain one).
fn include_parts(u: &Use<PinTarget>) -> Option<(String, String)> {
    let composed = u.value.as_ref().ok()?;
    let at = composed
        .parts
        .iter()
        .position(|p| matches!(p, Part::Computed { name, .. } if name == "@"))?;
    let text = |parts: &[Part]| {
        Composed {
            parts: parts.to_vec(),
        }
        .text()
    };
    Some((text(&composed.parts[..at]), text(&composed.parts[at + 1..])))
}

/// The reason of a use that no per-file target matches (D373; M3, T43): the
/// value reached the job through an anchor or `!reference`, so its scalar is
/// not written at an image path of its kind and has no editable position.
pub(crate) const NO_TARGET: &str =
    "no editable position: the value comes from an anchor or !reference";

/// The reason of a use in an entry that repeats a key (N6, D374).
const DUPLICATE_KEYS: &str = "the include entry has duplicate keys";

/// The claim join (V §5.4 step 2, D373): each use takes the per-file target
/// with its `(file, start)` and kind, and `claimed` holds the joined sites. A
/// use without one carries `Unsupported` and fails, still blocking the
/// definitions it read (VD37). A borrowed include entry (H1, T35a) sits at
/// its anchor's site, which may be another entry's target: it joins none.
pub(crate) fn join(
    p: Project<Target>,
    targets: &BTreeMap<FileId, Vec<PinTarget>>,
) -> Project<PinTarget> {
    let by_site: HashMap<_, _> = (targets.iter())
        .flat_map(|(f, ts)| ts.iter().map(|t| ((*f, t.start(), target_kind(t)), t)))
        .collect();
    let mut claimed = p.claimed;
    let uses = (p.uses.into_iter())
        .map(|u| {
            let site = (u.at.file, u.at.span.start);
            let borrowed = u.target == Target::Borrowed;
            let found = (!borrowed)
                .then(|| by_site.get(&(site.0, site.1, u.kind)))
                .flatten();
            claimed.extend(found.map(|_| site));
            with_target(u, found.map(|t| (*t).clone()))
        })
        .collect();
    Project {
        defs: p.defs,
        uses,
        occurrences: p.occurrences,
        claimed,
        orphans: p.orphans,
        declared: p.declared,
        exceeded: p.exceeded,
    }
}

/// `u` with the plugin's target, or, with none, a policy skip that keeps the
/// definitions the use read.
fn with_target(u: Use<Target>, found: Option<PinTarget>) -> Use<PinTarget> {
    let (value, target) = match found {
        Some(t) => (u.value, t),
        None => {
            let value = match &u.value {
                Ok(c) => c.text(),
                Err(f) => f.refused.as_ref().map_or_else(String::new, Composed::text),
            };
            let defs = defs_of(&u.value);
            let reason = Skip::new(ReasonClass::Policy, NO_TARGET);
            let failed = Failed {
                reason,
                defs,
                as_seen: None,
                refused: None,
            };
            let at = &u.at;
            let target = PinTarget::Unsupported {
                kind: u.kind,
                line: at.line,
                start: at.span.start,
                end: at.span.end,
                value,
                reason: NO_TARGET,
            };
            (Err(failed), target)
        }
    };
    let (kind, at, context, explicit) = (u.kind, u.at, u.context, u.explicit);
    Use {
        kind,
        at,
        context,
        value,
        explicit,
        target,
    }
}

/// The project model (V §5.3, §5.4 step 2; D373): the pipelines' uses joined
/// with the per-file targets of every file they sit in, each file discovered
/// once. Which kinds apply is the pass's business (V1d-2), not this model's.
pub(crate) fn project(
    files: &dyn ProjectFiles,
    env: &ProjectEnv,
    sel: &Selection,
) -> Project<PinTarget> {
    project_within(files, env, sel, env.units.unwrap_or(budget::MAX_UNITS))
}

/// `project` within `cap` units of work (M2, T43).
fn project_within(
    files: &dyn ProjectFiles,
    env: &ProjectEnv,
    sel: &Selection,
    cap: usize,
) -> Project<PinTarget> {
    let ev = evaluate_within(files, &inputs_of(env, sel), cap);
    let mut targets: BTreeMap<FileId, Vec<PinTarget>> = BTreeMap::new();
    let mut dups: Vec<(FileId, Range<usize>)> = Vec::new();
    for u in &ev.project.uses {
        let file = u.at.file;
        if targets.contains_key(&file) {
            continue;
        }
        let text = files.file(file).and_then(|f| f.text.as_ref().ok());
        let found = text.and_then(|t| discover_in(t, sel).ok());
        targets.insert(file, found.unwrap_or_default());
        let nodes = text.and_then(|t| scan(t, ScanOpts::default()).ok());
        dups.extend((duplicate_entries(&nodes.unwrap_or_default()).into_iter()).map(|r| (file, r)));
    }
    let mut p = block_duplicates(join(ev.project, &targets), &targets, &dups);
    if ev.over {
        p = claim_over(p, files, sel);
    }
    enforce_claims(&mut p, &targets, files, sel, ev.over);
    p
}

/// D373 amended (M2, T43): past the budget the pipelines not reached gave no
/// uses. Every `$` target of a run file not yet claimed is claimed and skipped
/// with the limit text, so neither pass writes it. Literal targets stay
/// per-file: they read no variable (D376).
fn claim_over(
    mut p: Project<PinTarget>,
    files: &dyn ProjectFiles,
    sel: &Selection,
) -> Project<PinTarget> {
    for f in files.run_files() {
        let Ok(text) = &f.text else { continue };
        let Ok(found) = discover_in(text, sel) else {
            continue;
        };
        for t in found.into_iter().filter(templated) {
            if !p.claimed.insert((f.id, t.start())) {
                continue;
            }
            p.uses.push(unmodelled_use(f.id, text, t, over()));
        }
    }
    p
}

#[cfg(test)]
thread_local!(static DISCOVERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// The targets of `text` with the selection's image paths (counted under
/// test: T26 N4, a dense run file costs ~1 KB per target per discovery).
fn discover_in(text: &str, sel: &Selection) -> Result<Vec<PinTarget>, ScanError> {
    #[cfg(test)]
    DISCOVERS.with(|n| n.set(n.get() + 1));
    discover_with(text, &sel.image_paths)
}

/// The use of a `$` target the model did not reach, failed with `failure`.
fn unmodelled_use(file: FileId, text: &str, t: PinTarget, failure: Failed) -> Use<PinTarget> {
    let span = t.start()..t.end();
    let at = Site::new(file, text, t.line(), span, t.value(), t.comment_ok());
    Use {
        kind: target_kind(&t),
        at,
        context: String::new(),
        value: Err(failure),
        explicit: false,
        target: t,
    }
}

/// The reason of a `$` target that no pipeline reached (D386): the model has a
/// gap, so the site is claimed and nothing writes it.
const NOT_MODELLED: &str = "internal: reference not modelled";

/// The claim invariant at run time (D386): every `$` target of a modelled file
/// or of a run file, whether or not a pipeline gave it a use, that no use
/// claimed becomes a claimed use that fails, so no per-file pin guesses at a
/// variable. The cut-offs of `claim_over` are claimed by then: `over`, it
/// claimed every `$` target of every run file, so a run file without a use
/// is not discovered again (T26 N4: ~1 KB per target of a dense file).
fn enforce_claims(
    p: &mut Project<PinTarget>,
    targets: &BTreeMap<FileId, Vec<PinTarget>>,
    files: &dyn ProjectFiles,
    sel: &Selection,
    over: bool,
) {
    let unused = (files.run_files().iter()).filter(|f| !over && !targets.contains_key(&f.id));
    let discovered: Vec<(FileId, Vec<PinTarget>)> = unused
        .filter_map(|f| {
            let found = discover_in(f.text.as_ref().ok()?, sel);
            Some((f.id, found.ok()?))
        })
        .collect();
    let known = targets.iter().map(|(f, ts)| (*f, ts));
    for (file, found) in known.chain(discovered.iter().map(|(f, ts)| (*f, ts))) {
        let Some(text) = files.file(file).and_then(|f| f.text.as_ref().ok()) else {
            continue;
        };
        for t in found.iter().filter(|t| templated(t)) {
            if p.claimed.insert((file, t.start())) {
                let reason = Skip::new(ReasonClass::Error, NOT_MODELLED);
                let failure = Failed {
                    reason,
                    defs: BTreeSet::new(),
                    as_seen: None,
                    refused: None,
                };
                p.uses.push(unmodelled_use(file, text, t.clone(), failure));
            }
        }
    }
}

/// A target the model claims (D376): a `$` in its value, or in an include's
/// project; templated helm charts stay per-file.
fn templated(t: &PinTarget) -> bool {
    match t {
        PinTarget::IncludeRef { value, project, .. } => {
            value.contains('$') || project.contains('$')
        }
        PinTarget::HelmOci { .. } => false,
        _ => t.value().contains('$'),
    }
}

/// N6 (D374): in an entry that repeats a key, the model's use (the last key)
/// and discover's target (the first) differ, and neither is safe to write: the
/// use fails, and every include or component target in the entry is claimed.
fn block_duplicates(
    mut p: Project<PinTarget>,
    targets: &BTreeMap<FileId, Vec<PinTarget>>,
    dups: &[(FileId, Range<usize>)],
) -> Project<PinTarget> {
    for (file, range) in dups {
        let entry = |u: &&mut Use<PinTarget>| {
            matches!(u.kind, COMPONENT | INCLUDE)
                && u.at.file == *file
                && range.contains(&u.at.span.start)
        };
        let mut hit = false;
        for u in p.uses.iter_mut().filter(entry) {
            let defs = defs_of(&u.value);
            let reason = Skip::new(ReasonClass::Policy, DUPLICATE_KEYS);
            u.value = Err(Failed {
                reason,
                defs,
                as_seen: None,
                refused: None,
            });
            hit = true;
        }
        let inside = |t: &&PinTarget| {
            matches!(target_kind(t), COMPONENT | INCLUDE) && range.contains(&t.start())
        };
        let ts = if hit { &targets[file][..] } else { &[] };
        p.claimed
            .extend(ts.iter().filter(inside).map(|t| (*file, t.start())));
    }
    p
}

/// The definitions a use read, whether or not it composed.
fn defs_of(value: &Result<Composed, Failed>) -> BTreeSet<DefId> {
    match value {
        Ok(c) => c.defs(),
        Err(f) => f.defs.clone(),
    }
}

/// The GitLab facts of the project (D319, D339): field by field, the hosts in
/// config order.
pub(crate) fn facts_of(env: &ProjectEnv) -> Facts {
    Facts {
        origin: env.origin.clone(),
        gitlab_primary: env.gitlab_primary.clone(),
        gitlab_explicit: env.gitlab_explicit,
        gitlab_hosts: env.gitlab_hosts.clone(),
        registry_image: env.registry_image.clone(),
    }
}

/// The pipeline inputs of one project (D334, D350): the predefined values of
/// its facts, and the selection's `image-paths`.
pub(crate) fn inputs_of(env: &ProjectEnv, sel: &Selection) -> Inputs {
    Inputs {
        image_paths: sel.image_paths.clone(),
        no_match: if sel.strict {
            NoMatch::Strict
        } else {
            NoMatch::GitLab
        },
        follow: env.follow,
        api_includes: env.api_includes,
        api_sources: env.api_sources,
        unseen_include: env.unseen_include,
        ..Inputs::new(predefined::computed(&facts_of(env)))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pin_core::files::{MemFiles, ProjectFiles};
    use pin_core::origin::{Composed, FileId, Part, Site};
    use pin_core::plugin::{KindSet, Selection};

    use std::borrow::Cow;
    use std::cell::Cell;

    use super::*;
    use crate::discover::discover;
    use crate::pipeline::evaluate;
    use crate::{COMPONENT, IMAGE, INCLUDE, KINDS};

    /// A use whose composed value is `pieces` joined by the computed `@`
    /// (as `compose_pair` joins a project and a ref).
    fn use_of(target: PinTarget, kind: &'static str, pieces: &[&str]) -> Use<PinTarget> {
        let mut parts = Vec::new();
        for (i, piece) in pieces.iter().enumerate() {
            if i > 0 {
                parts.push(Part::Computed {
                    name: "@".into(),
                    value: "@".into(),
                });
            }
            let site = Site::new(FileId(0), piece, 0, 0..piece.len(), piece, true);
            parts.push(Part::Literal {
                at: site,
                range: 0..piece.len(),
                text: piece.to_string(),
            });
        }
        let text: String = pieces.concat();
        Use {
            kind,
            at: Site::new(FileId(0), &text, 0, 0..text.len(), &text, true),
            context: String::new(),
            value: Ok(Composed { parts }),
            explicit: false,
            target,
        }
    }

    fn image_use(value: &str) -> Use<PinTarget> {
        let t = PinTarget::Image {
            kind: IMAGE,
            line: 0,
            start: 0,
            end: value.len(),
            value: value.into(),
        };
        use_of(t, IMAGE, &[value])
    }

    fn component_use(value: &str) -> Use<PinTarget> {
        let t = PinTarget::Component {
            line: 0,
            start: 0,
            end: value.len(),
            value: value.into(),
            parts: parse_component_ref(value),
            comment_ok: true,
            shared_line: false,
        };
        use_of(t, COMPONENT, &[value])
    }

    fn include_use(project: &str, reference: &str) -> Use<PinTarget> {
        let t = PinTarget::IncludeRef {
            line: 0,
            start: 0,
            end: reference.len(),
            value: reference.into(),
            project: project.into(),
            flow: false,
            comment_ok: true,
            shared_line: false,
            alias_read: None,
        };
        use_of(t, INCLUDE, &[project, reference])
    }

    fn parse_of(u: &Use<PinTarget>, env: &ProjectEnv) -> Result<Parsed, Skip> {
        let text = u.value.as_ref().expect("composed").text();
        parse_use(u, &text, env)
    }

    #[test]
    fn parse_image_ok() {
        let got = parse_of(&image_use("alpine:3.20"), &env());
        let want = ImageRef::parse("alpine:3.20").unwrap();
        assert_eq!(got, Ok(Parsed::Image(want)));
    }

    #[test]
    fn parse_image_err_text() {
        // The per-file text of an unparseable image (decide.rs).
        let err = parse_of(&image_use("a b"), &env()).unwrap_err();
        assert_eq!(err.text, "unparseable reference");
        assert_eq!(err.class, ReasonClass::Policy);
    }

    #[test]
    fn parse_component_host_from_text() {
        // The host is the text's, not the project's primary host.
        let got = parse_of(&component_use("other.example.com/g/p/name@1.0"), &env());
        let Ok(Parsed::Component(c)) = got else {
            panic!("component: {got:?}");
        };
        assert_eq!(c.host, "other.example.com");
        assert_eq!((c.project.as_str(), c.name.as_str()), ("g/p", "name"));
    }

    #[test]
    fn parse_include_host_is_primary() {
        // VD63: an include's host is the primary GitLab host, never the first
        // of the configured hosts.
        let mut e = env();
        e.gitlab_hosts = vec!["other.example.com".into()];
        let got = parse_of(&include_use("group/proj", "v1.2"), &e);
        assert_eq!(
            got,
            Ok(Parsed::Include {
                host: "gitlab.example.com".into(),
                project: "group/proj".into(),
                reference: "v1.2".into(),
            })
        );
    }

    /// E38b: the split is at the first computed `@`; a second computed `@`
    /// belongs to the ref.
    #[test]
    fn parse_include_ref_splits_at_first_computed_at() {
        let t = PinTarget::IncludeRef {
            line: 0,
            start: 0,
            end: 6,
            value: "v1@x".into(),
            project: "group/proj".into(),
            flow: false,
            comment_ok: true,
            shared_line: false,
            alias_read: None,
        };
        let u = use_of(t, INCLUDE, &["group/proj", "v1", "x"]);
        let got = parse_of(&u, &env());
        let Ok(Parsed::Include {
            project, reference, ..
        }) = got
        else {
            panic!("include: {got:?}");
        };
        assert_eq!(
            (project.as_str(), reference.as_str()),
            ("group/proj", "v1@x")
        );
    }

    #[test]
    fn parse_include_ref_with_at() {
        // A ref may contain `@`: the split is the composed `@`, not a text one.
        let got = parse_of(&include_use("group/proj", "v1@x"), &env());
        let Ok(Parsed::Include {
            project, reference, ..
        }) = got
        else {
            panic!("include: {got:?}");
        };
        assert_eq!(
            (project.as_str(), reference.as_str()),
            ("group/proj", "v1@x")
        );
    }

    fn env() -> ProjectEnv {
        ProjectEnv {
            git_root: "/repo".into(),
            gitlab_primary: "gitlab.example.com".into(),
            gitlab_explicit: true,
            gitlab_hosts: vec!["z.example.com".into(), "a.example.com:8443".into()],
            origin: Some(pin_core::git::Remote {
                host: "gitlab.example.com".into(),
                port: None,
                path: "group/proj".into(),
            }),
            registry_image: Some(Ok("registry.example.com/group/proj".into())),
            units: None,
            ..ProjectEnv::default()
        }
    }

    #[test]
    fn artifact_docker_hub_equal() {
        // Docker Hub's two spellings name one image (D352).
        let short = artifact(&Parsed::Image(ImageRef::parse("alpine:3.20").unwrap()));
        let long = artifact(&Parsed::Image(
            ImageRef::parse("docker.io/library/alpine:3.20").unwrap(),
        ));
        assert!(short.is_some());
        assert_eq!(short, long);
    }

    #[test]
    fn artifact_include_text() {
        let p = Parsed::Include {
            host: "gitlab.example.com".into(),
            project: "group/proj".into(),
            reference: "v1.2".into(),
        };
        assert_eq!(
            artifact(&p).as_deref(),
            Some("gitlab.example.com/group/proj@v1.2")
        );
    }

    #[test]
    fn location_host_equals_request_host() {
        // VD63: for every use, the artifact names the host the location looks up.
        let parsed = [
            Parsed::Image(ImageRef::parse("alpine:3.20").unwrap()),
            Parsed::Image(ImageRef::parse("reg.example:5000/x/y:1").unwrap()),
            Parsed::Component(parse_component_ref("gitlab.example.com/g/p/name@1.0").unwrap()),
            Parsed::Include {
                host: "gitlab.example.com:8443".into(),
                project: "group/proj".into(),
                reference: "v1".into(),
            },
        ];
        for p in &parsed {
            let loc = location(p).expect("a location");
            let art = artifact(p).expect("an artifact");
            let host = art.split_once('/').map(|(h, _)| h).unwrap_or_default();
            assert!(
                host == loc.host || host.starts_with(&format!("{}:", loc.host)),
                "{art} vs {loc:?}"
            );
        }
    }

    /// The model of one `.gitlab-ci.yml` and the targets `discover` finds in it
    /// (changed by `tweak`), as the join sees them.
    fn evaluated(
        text: &str,
        tweak: impl Fn(&mut Vec<PinTarget>),
    ) -> (Project<Target>, BTreeMap<FileId, Vec<PinTarget>>) {
        let files = MemFiles::new().run(".gitlab-ci.yml", text);
        let ev = evaluate(&files, &Inputs::default());
        let mut targets = discover(text).unwrap();
        tweak(&mut targets);
        let id = files.run_files()[0].id;
        (ev.project, BTreeMap::from([(id, targets)]))
    }

    fn joined(text: &str) -> Project<PinTarget> {
        let (p, targets) = evaluated(text, |_| {});
        join(p, &targets)
    }

    fn target_values(p: &Project<PinTarget>) -> Vec<&str> {
        p.uses.iter().map(|u| u.target.value()).collect()
    }

    fn no_position(u: &Use<PinTarget>) -> bool {
        let Err(f) = &u.value else { return false };
        f.reason.text == NO_TARGET && f.reason.class == ReasonClass::Policy && f.as_seen.is_none()
    }

    #[test]
    fn join_by_site() {
        let p = joined("variables:\n  A: x\njob:\n  image: $A:1\n");
        assert_eq!(target_values(&p), ["$A:1"]);
        assert!(matches!(&p.uses[0].target, PinTarget::Image { kind, .. } if *kind == IMAGE));
        assert!(p.uses[0].value.is_ok());
        assert_eq!(
            p.claimed,
            BTreeSet::from([(p.uses[0].at.file, p.uses[0].at.span.start)])
        );
    }

    #[test]
    fn join_two_targets_one_line() {
        // A flow sequence: two targets on one line, each its own site.
        let p = joined("variables:\n  X: a\n  Y: b\njob:\n  services: [a:$X, b:$Y]\n");
        assert_eq!(target_values(&p), ["a:$X", "b:$Y"]);
        assert_eq!(p.claimed.len(), 2);
    }

    #[test]
    fn join_kind_must_match() {
        // A target of another kind at the same site is no match.
        let (p, targets) = evaluated("variables:\n  A: x\njob:\n  image: $A:1\n", |ts| {
            for t in ts {
                if let PinTarget::Image { kind, .. } = t {
                    *kind = crate::SERVICE;
                }
            }
        });
        let p = join(p, &targets);
        assert!(no_position(&p.uses[0]));
        assert!(p.claimed.is_empty());
    }

    #[test]
    fn join_without_target_is_policy_skip() {
        // The use stays a blocker (VD37): its definitions are kept.
        let (p, _) = evaluated("variables:\n  A: x\njob:\n  image: $A:1\n", |_| {});
        let want = p.uses[0].value.as_ref().unwrap().defs();
        assert!(!want.is_empty());
        let p = join(p, &BTreeMap::new());
        assert!(no_position(&p.uses[0]));
        assert_eq!(p.uses[0].value.as_ref().unwrap_err().defs, want);
        assert!(
            matches!(&p.uses[0].target, PinTarget::Unsupported { reason, .. } if *reason == NO_TARGET)
        );
        assert!(p.claimed.is_empty());
    }

    #[test]
    fn join_borrowed_entry_claims_no_other_entry() {
        // H1 (T35a, P1R): the `$` entry's `ref:` is an alias of the literal
        // entry's; its use sits at that entry's target and must not take it.
        let text = "include:\n  - project: g/lit\n    ref: &r v1\n    file: a.yml\n  - project: $X/p\n    ref: *r\n    file: b.yml\n";
        let p = joined(text);
        assert_eq!(p.uses.len(), 1);
        assert!(
            matches!(&p.uses[0].target, PinTarget::Unsupported { reason, .. } if *reason == NO_TARGET)
        );
        assert!(p.uses[0].value.is_err());
        assert!(p.claimed.is_empty());
    }

    #[test]
    fn join_in_list_anchor_claims_once() {
        // Two jobs read one site through `extends`: both uses join the one
        // target, and the site is claimed once.
        let text =
            "variables:\n  A: x\n.t:\n  image: $A:1\nj1:\n  extends: .t\nj2:\n  extends: .t\n";
        let p = joined(text);
        assert_eq!(target_values(&p), ["$A:1", "$A:1"]);
        assert_eq!(p.claimed.len(), 1);
    }

    /// 20 roots, each with a `$` image and a literal service, over one shared
    /// include of 50 jobs: 15 000 units stop the model before the last root.
    fn over_budget_roots() -> MemFiles {
        let jobs: String = (0..50)
            .map(|i| format!("j{i}: {{image: a:$X}}\n"))
            .collect();
        let big = format!("variables:\n  X: '1'\n{jobs}");
        (0..20).fold(MemFiles::new().run("big.yml", &big), |f, r| {
            let root = format!("include: big.yml\nk{r}:\n  image: b:$X\n  services: [db:1]\n");
            f.run(&format!("r{r}.yml"), &root)
        })
    }

    /// M-3 (T45): the project says when its budget ran out, for V1d-2's
    /// post-check; a project within it does not.
    #[test]
    fn project_reports_over() {
        let files = over_budget_roots();
        let sel = Selection::from(KindSet::defaults(&KINDS));
        assert!(project_within(&files, &env(), &sel, 1).exceeded.is_some());
        let whole = project_within(&files, &env(), &sel, budget::MAX_UNITS);
        assert!(whole.exceeded.is_none());
    }

    #[test]
    fn over_budget_claims_every_dollar_target() {
        // D373 amended (M2, T43): past the budget nothing is written. Every
        // `$` target of a run file is claimed and skipped with the limit text,
        // reached or not; literal targets stay per-file (legacy resolve).
        let files = over_budget_roots();
        let sel = Selection::from(KindSet::defaults(&KINDS));
        let p = project_within(&files, &env(), &sel, 30_000);
        assert!(p.uses.len() < 20 * 51, "the model stopped early");
        for u in &p.uses {
            let reason = u.value.as_ref().err().map(|f| &*f.reason.text);
            assert_eq!(reason, Some(budget::OVER));
        }
        let blocked: BTreeSet<_> = p.occurrences.iter().map(|o| o.def).collect();
        assert!(!p.defs.is_empty() && p.defs.iter().all(|d| blocked.contains(&d.id)));
        for f in files.run_files() {
            for t in discover(f.text.as_ref().unwrap()).unwrap() {
                let (site, dollar) = ((f.id, t.start()), t.value().contains('$'));
                let what = format!("{}@{}", f.rel, t.start());
                assert_eq!(p.claimed.contains(&site), dollar, "claimed {what}");
                let used = p.uses.iter().any(|u| (u.at.file, u.at.span.start) == site);
                assert_eq!(used, dollar, "skipped {what}");
            }
        }
    }

    /// T26 N4 (V1d2b.T34): past the budget a run file without a use is
    /// discovered once (by `claim_over`), not again by `enforce_claims`,
    /// and every `$` target still becomes one use with the limit text.
    #[test]
    fn over_budget_discovers_a_file_without_use_once() {
        let text = "a:\n  image: $A\n  services: [$A, $B, c:1]\n";
        let files = MemFiles::new().run(".gitlab-ci.yml", text);
        let sel = Selection::from(KindSet::defaults(&KINDS));
        DISCOVERS.with(|n| n.set(0));
        let p = project_within(&files, &env(), &sel, 1);
        assert_eq!(DISCOVERS.with(Cell::get), 1);
        let starts: Vec<usize> = (discover(text).unwrap().iter())
            .filter(|t| t.value().contains('$'))
            .map(PinTarget::start)
            .collect();
        let used: Vec<usize> = p.uses.iter().map(|u| u.at.span.start).collect();
        assert_eq!(used, starts);
        for u in &p.uses {
            let reason = u.value.as_ref().err().map(|f| &*f.reason.text);
            assert_eq!(reason, Some(budget::OVER));
            let shared = |f: &Failed| matches!(f.reason.text, Cow::Borrowed(_));
            assert!(u.value.as_ref().is_err_and(shared), "one text, shared");
        }
    }

    /// E42b: past the budget the claim scan reads the selection's image
    /// paths, so a `$` target at a configured path is claimed too.
    #[test]
    fn over_budget_claims_configured_image_path() {
        let files = over_budget_roots().run("zz-custom.yml", "c:\n  myimg: a:$X\n");
        let mut sel = Selection::from(KindSet::defaults(&KINDS));
        sel.image_paths = pin_core::plugin::ImagePaths::parse_all(["*.myimg"]).unwrap();
        let p = project_within(&files, &env(), &sel, 15_000);
        let id = files.get("zz-custom.yml").expect("zz-custom.yml").id;
        assert!(p.claimed.iter().any(|(file, _)| *file == id));
    }

    fn selection_strict(strict: bool) -> Selection {
        Selection {
            strict,
            ..Selection::from(KindSet::defaults(&KINDS))
        }
    }

    fn dollar_image_use(p: &Project<PinTarget>) -> &Use<PinTarget> {
        let at = |u: &&Use<PinTarget>| u.target.value().contains("$TAG");
        p.uses.iter().find(at).expect("the $TAG image use")
    }

    #[test]
    fn lenient_selection_includes_nothing_for_no_match() {
        // D348: GitLab includes nothing for a glob without a match.
        let text = "include: 'ci/*.yml'\nvariables:\n  TAG: '1'\njob:\n  image: reg.example.com/app:$TAG\n";
        let files = MemFiles::new().run(".gitlab-ci.yml", text);
        let lenient = project(&files, &env(), &selection_strict(false));
        assert!(dollar_image_use(&lenient).value.is_ok());
        let strict = project(&files, &env(), &selection_strict(true));
        let err = dollar_image_use(&strict).value.as_ref().unwrap_err();
        assert!(err.reason.text.contains("no file matches"), "{err:?}");
    }

    #[test]
    fn units_from_env_cap_the_model() {
        let files = over_budget_roots();
        let sel = Selection::from(KindSet::defaults(&KINDS));
        let capped = ProjectEnv {
            units: Some(1),
            ..env()
        };
        assert!(project(&files, &capped, &sel).exceeded.is_some());
        assert!(project(&files, &env(), &sel).exceeded.is_none());
    }

    /// One run file of `text` with its discovered targets, for `enforce_claims`.
    fn claim_case(text: &str) -> (MemFiles, FileId, BTreeMap<FileId, Vec<PinTarget>>) {
        let files = MemFiles::new().run(".gitlab-ci.yml", text);
        let id = files.run_files()[0].id;
        let targets = BTreeMap::from([(id, discover(text).unwrap())]);
        (files, id, targets)
    }

    #[test]
    fn unclaimed_dollar_target_becomes_internal_use() {
        let (files, id, targets) = claim_case("job:\n  image: $A:1\n");
        let mut p = Project::default();
        enforce_claims(
            &mut p,
            &targets,
            &files,
            &Selection::from(KindSet::defaults(&KINDS)),
            false,
        );
        let start = targets[&id][0].start();
        assert_eq!(p.claimed, BTreeSet::from([(id, start)]));
        let [u] = &p.uses[..] else {
            panic!("one use: {:?}", p.uses);
        };
        assert_eq!((u.at.file, u.at.span.start, u.kind), (id, start, IMAGE));
        let f = u.value.as_ref().unwrap_err();
        assert_eq!(f.reason.text, "internal: reference not modelled");
        assert!(f.defs.is_empty() && f.as_seen.is_none());
    }

    /// The invariant does not depend on a file having a use: a run file that
    /// no pipeline read is discovered by `enforce_claims` itself.
    #[test]
    fn run_file_without_use_is_claimed() {
        let text = "job:\n  image: $A:1\n";
        let files = MemFiles::new().run(".gitlab-ci.yml", text);
        let id = files.run_files()[0].id;
        let mut p = Project::default();
        let sel = Selection::from(KindSet::defaults(&KINDS));
        enforce_claims(&mut p, &BTreeMap::new(), &files, &sel, false);
        let start = discover(text).unwrap()[0].start();
        assert_eq!(p.claimed, BTreeSet::from([(id, start)]));
        let [u] = &p.uses[..] else {
            panic!("one use: {:?}", p.uses);
        };
        let f = u.value.as_ref().unwrap_err();
        assert_eq!(f.reason.text, "internal: reference not modelled");
    }

    /// Guard (green at RED): a claimed `$` target and a literal one add no use.
    #[test]
    fn claimed_and_literal_targets_add_no_use() {
        let (files, id, targets) = claim_case("a:\n  image: $A:1\nb:\n  image: alpine:3.20\n");
        let first = targets[&id][0].start();
        let mut p = Project::default();
        p.claimed.insert((id, first));
        enforce_claims(
            &mut p,
            &targets,
            &files,
            &Selection::from(KindSet::defaults(&KINDS)),
            false,
        );
        assert!(p.uses.is_empty(), "{:?}", p.uses);
        assert_eq!(p.claimed, BTreeSet::from([(id, first)]));
    }

    /// Guard (green at RED): a templated helm chart stays per-file (plan review
    /// M4; `skipped (templated reference)`).
    #[test]
    fn helm_templated_target_stays_per_file() {
        let text = "job:\n  image: reg.example.com/app:$TAG\n  script:\n    - helm install z oci://ghcr.io/$ORG/charts/app --version 1.0.0\n";
        let files = MemFiles::new().run(".gitlab-ci.yml", text);
        let helm = discover(text).unwrap();
        let helm = helm.iter().find(|t| matches!(t, PinTarget::HelmOci { .. }));
        let helm = helm.expect("a templated helm target");
        assert!(helm.value().contains('$'));
        let p = project(&files, &env(), &Selection::from(KindSet::defaults(&KINDS)));
        let at = |u: &Use<PinTarget>| u.at.span.start == helm.start();
        assert!(!p.claimed.iter().any(|(_, s)| *s == helm.start()));
        assert!(!p.uses.iter().any(at), "no use at the helm site");
        assert!(p.uses.iter().any(|u| u.target.value().contains("$TAG")));
    }

    /// D409, V §16 C3b: a component entry whose host is computed is a use in
    /// both include forms, with a `Computed` host part, claimed (so the pass
    /// drops the per-file `templated host` target).
    #[test]
    fn component_entries_claimed_in_both_forms() {
        let spellings = [
            "$CI_SERVER_FQDN/g/p/name@1.2.0",
            "${CI_SERVER_FQDN}/g/p/name@1.2.0",
            "$CI_SERVER_HOST/g/p/name@1.2.0",
        ];
        let forms = [
            "include:\n  - component: {c}\n",
            "include:\n  component: {c}\n",
        ];
        for form in forms {
            for spelling in spellings {
                let text = form.replace("{c}", spelling);
                let files = MemFiles::new().run(".gitlab-ci.yml", &text);
                let sel = Selection::from(KindSet::defaults(&KINDS));
                let p = project(&files, &env(), &sel);
                let what = format!("{spelling} in {form:?}");
                let [u] = &p.uses[..] else {
                    panic!("one use for {what}: {:?}", p.uses);
                };
                assert_eq!(u.kind, COMPONENT, "{what}");
                let host = u.value.as_ref().unwrap_or_else(|e| panic!("{what}: {e:?}"));
                let first = host.parts.first();
                assert!(matches!(first, Some(Part::Computed { .. })), "{what}");
                assert_eq!(host.text(), "gitlab.example.com/g/p/name@1.2.0", "{what}");
                let claimed = (u.at.file, u.at.span.start);
                assert!(p.claimed.contains(&claimed), "claimed {what}");
            }
        }
    }

    #[test]
    fn facts_field_by_field() {
        let e = env();
        let f = facts_of(&e);
        assert_eq!(f.origin, e.origin);
        assert_eq!(f.gitlab_primary, e.gitlab_primary);
        assert_eq!(f.gitlab_explicit, e.gitlab_explicit);
        assert_eq!(f.registry_image, e.registry_image);
    }

    #[test]
    fn facts_hosts_keep_order() {
        // D339: config order, never sorted.
        let f = facts_of(&env());
        assert_eq!(f.gitlab_hosts, vec!["z.example.com", "a.example.com:8443"]);
    }

    #[test]
    fn inputs_take_image_paths() {
        // D334: the selection's image-paths reach the inputs.
        let mut sel = Selection::from(KindSet::defaults(&KINDS));
        sel.image_paths = pin_core::plugin::ImagePaths::parse_all(["a.b"]).unwrap();
        let inputs = inputs_of(&env(), &sel);
        assert_eq!(inputs.image_paths, sel.image_paths);
    }

    #[test]
    fn inputs_take_api_switches() {
        // D456, D483: the run's switches reach the inputs.
        let sel = Selection::from(KindSet::defaults(&KINDS));
        for (api_includes, api_sources) in [(true, false), (false, true)] {
            let env = ProjectEnv {
                api_includes,
                api_sources,
                ..env()
            };
            let inputs = inputs_of(&env, &sel);
            assert_eq!(
                (inputs.api_includes, inputs.api_sources),
                (api_includes, api_sources)
            );
        }
    }

    #[test]
    fn inputs_registry_image() {
        // The registry image of the environment is the predefined CI_REGISTRY_IMAGE.
        let sel = Selection::from(KindSet::defaults(&KINDS));
        let inputs = inputs_of(&env(), &sel);
        assert_eq!(
            inputs
                .computed
                .get("CI_REGISTRY_IMAGE")
                .and_then(Result::ok),
            Some("registry.example.com/group/proj".to_string())
        );
    }
}
