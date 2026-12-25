//! The share check (V §5.4 steps 3–4, §5.6): uses grouped by edit site,
//! and every sharing outcome of a group in VD38 order. Pure; the pass
//! supplies what policy decided (`Seen`).

use std::collections::BTreeMap;

use crate::origin::{
    Class, Composed, DefId, Definition, FileId, Leaf, Occurrence, Part, Project, Site, Use,
};
use crate::policy::anyway::AnywayCase;
use crate::report::{ReasonClass, Skip};

/// M4 (T43): the longest name (`$NAME`, a use's context) and the longest
/// other file-derived text (a reference, a path, a nested reason) a reason
/// copies, in chars; a longer one is cut and ends in `…`. The sink escapes.
pub const NAME_MAX: usize = 64;
pub const TEXT_MAX: usize = 200;

/// `text` cut to `max` chars, with `…` when cut.
pub fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        // Of the exact size: a hostile file may have many of them kept.
        Some((end, _)) => [&text[..end], "…"].concat(),
        None => text.to_string(),
    }
}

/// What policy decided about one use, as plain data from the pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// Step 3 drop (VD9, VD10): `pinning off by <rule>` or `ignored`.
    pub dropped: Option<String>,
    /// The rule table's `off` in the group (VD35): the rule label.
    pub off: Option<String>,
    /// `Plugin::artifact` of the use's parse; `None`: composed text.
    pub artifact: Option<String>,
    /// The decided style's name, for VD35 (`None` when off).
    pub style: Option<String>,
    /// D502: what the reasons may show of the use (`guard::shown`).
    pub shown: Shown,
    /// Case E (D490): the VD5 reason of a use lent its `as_seen`
    /// composition (`run::pass::unseen`); set per use by the pass.
    pub unseen: Option<Skip>,
}

/// D502 (§F.7): what a printer may show of one use; only
/// `run::pass::guard::shown` decides it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    /// The printer's own text (BA's).
    #[default]
    Text,
    /// The use site's token as written: its composed text holds followed
    /// text and its group was not looked up.
    AsWritten(String),
    /// `<label>:<line>` only: the use is sited in a followed file.
    SiteOnly(String),
}

impl Shown {
    /// The text to print: `text()` for [`Shown::Text`], else the one held.
    pub fn or_text(self, text: impl FnOnce() -> String) -> String {
        match self {
            Shown::Text => text(),
            Shown::AsWritten(s) | Shown::SiteOnly(s) => s,
        }
    }
}

/// The uses that read one edit site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub site: Site,
    pub def: Option<DefId>,
    pub class: Class,
    pub uses: Vec<usize>,
    pub mark: Option<Skip>,
}

/// The groups of the project's `Ok`, non-dropped uses (V §5.4 step 3),
/// in first-use order; uses in `(file, line, span.start)` order.
pub fn groups<T>(p: &Project<T>, seen: &[Seen]) -> Vec<Group> {
    let mut order: Vec<usize> = (0..p.uses.len())
        .filter(|&i| p.uses[i].value.is_ok() && seen[i].dropped.is_none())
        .collect();
    order.sort_by_key(|&i| use_key(&p.uses[i]));
    let mut out: Vec<Group> = Vec::new();
    let mut index: BTreeMap<(FileId, usize), usize> = BTreeMap::new();
    for i in order {
        let u = &p.uses[i];
        let Ok(c) = &u.value else { continue };
        let (site, def, mark) = tail_site(p, u, c);
        let class = c.class().unwrap_or(Class::Literal);
        match index.get(&(site.file, site.span.start)) {
            Some(&g) => {
                out[g].uses.push(i);
                out[g].class = stronger(out[g].class, class);
                // N2 (T37): the first mark of any use, not only the first use's.
                out[g].mark = out[g].mark.take().or(mark);
            }
            None => {
                index.insert((site.file, site.span.start), out.len());
                out.push(Group {
                    site,
                    def,
                    class,
                    uses: vec![i],
                    mark,
                });
            }
        }
    }
    out
}

fn use_key<T>(u: &Use<T>) -> (FileId, usize, usize) {
    site_key(&u.at)
}

/// The order key of "first" everywhere: `(file, line, span.start)`.
fn site_key(at: &Site) -> (FileId, usize, usize) {
    (at.file, at.line, at.span.start)
}

/// The edit site of a use's tail, its innermost definition and its mark
/// (step 3). A literal tail is edited at its own site (a definition's value,
/// or the use's literal); a frozen definition marks it. A computed tail is
/// edited at its innermost definition, else at the use, and always marked.
fn tail_site<T>(p: &Project<T>, u: &Use<T>, c: &Composed) -> (Site, Option<DefId>, Option<Skip>) {
    match c.tail() {
        Some(Leaf::Literal { at, via, .. }) => {
            let def = via.last().copied();
            let mark = def
                .and_then(|d| def_of(p, d))
                .and_then(|d| d.frozen.clone());
            (at.clone(), def, mark)
        }
        Some(Leaf::Computed { name, via, .. }) => {
            let def = via.last().copied();
            let site = def
                .and_then(|d| def_of(p, d))
                .map_or_else(|| u.at.clone(), |d| d.at.clone());
            let mark = Skip::new(
                ReasonClass::UnknownValue,
                format!("the reference ends in ${name} (computed; nothing to edit)"),
            );
            (site, def, Some(mark))
        }
        None => (u.at.clone(), None, None),
    }
}

/// N3 (T37): ids are table indices in practice (O(1)); the scan keeps any
/// other numbering correct.
pub(crate) fn def_of<T>(p: &Project<T>, id: DefId) -> Option<&Definition> {
    let direct = p.defs.get(id.0 as usize).filter(|d| d.id == id);
    direct.or_else(|| p.defs.iter().find(|d| d.id == id))
}

fn stronger(a: Class, b: Class) -> Class {
    if rank(b) > rank(a) { b } else { a }
}

fn rank(c: Class) -> u8 {
    match c {
        Class::Literal => 0,
        Class::Variable => 1,
        Class::VariablePart => 2,
    }
}

/// What the check reads: the project, the pass's decisions per use, and the
/// file table (`in_run`, `display`: `f:l` and the names in texts).
pub struct Scene<'a, T> {
    pub project: &'a Project<T>,
    pub seen: &'a [Seen],
    pub in_run: &'a dyn Fn(FileId) -> bool,
    pub display: &'a dyn Fn(FileId) -> String,
}

/// Built once per project: the `Ok` uses that read each definition, every
/// use per use site `(file, span.start)`, and the definitions per value site.
pub struct Reach {
    uses: BTreeMap<DefId, Vec<usize>>,
    failed: BTreeMap<DefId, Vec<usize>>,
    occ: BTreeMap<DefId, Vec<usize>>,
    sites: BTreeMap<(FileId, usize), Vec<usize>>,
    defs_at: BTreeMap<(FileId, usize), Vec<DefId>>,
}

impl Reach {
    pub fn new<T>(p: &Project<T>) -> Reach {
        let mut uses: BTreeMap<DefId, Vec<usize>> = BTreeMap::new();
        let mut failed: BTreeMap<DefId, Vec<usize>> = BTreeMap::new();
        let mut sites: BTreeMap<(FileId, usize), Vec<usize>> = BTreeMap::new();
        for (i, u) in p.uses.iter().enumerate() {
            sites
                .entry((u.at.file, u.at.span.start))
                .or_default()
                .push(i);
            match &u.value {
                Ok(c) => {
                    for d in c.defs() {
                        uses.entry(d).or_default().push(i);
                    }
                }
                Err(f) => {
                    for &d in &f.defs {
                        failed.entry(d).or_default().push(i);
                    }
                }
            }
        }
        let mut occ: BTreeMap<DefId, Vec<usize>> = BTreeMap::new();
        for (i, o) in p.occurrences.iter().enumerate() {
            occ.entry(o.def).or_default().push(i);
        }
        let mut defs_at: BTreeMap<(FileId, usize), Vec<DefId>> = BTreeMap::new();
        for d in &p.defs {
            defs_at
                .entry((d.at.file, d.at.span.start))
                .or_default()
                .push(d.id);
        }
        Reach {
            uses,
            failed,
            occ,
            sites,
            defs_at,
        }
    }

    /// F4 (VD11 narrowed): occurrence `o` of one of `ds` reads the value
    /// `g` pins: at a use of `g` (through the definition that use's scalar
    /// is, `$E`) it reads that use's value; through another definition it
    /// reads that definition's value, which the uses do not show (never);
    /// else it reads the edit site's value. Either holds only when every use
    /// reads it whole (`whole`, structurally; H2, T35b): a reader in another
    /// scope may see another value of a part the uses composed. An opaque
    /// occurrence (a forwarded variable, a stopped scan; S-H1, T39f) stands
    /// for readers not modelled: never.
    fn same_value(&self, o: &Occurrence, g: &Group, ds: &[DefId], whole: bool) -> bool {
        if !whole || o.opaque {
            return false;
        }
        let key = (o.at.file, o.at.span.start);
        let at_use = self.sites.get(&key).into_iter().flatten();
        if at_use.into_iter().any(|i| g.uses.contains(i)) {
            return true;
        }
        let through = self.defs_at.get(&key).into_iter().flatten();
        !through.into_iter().any(|e| !ds.contains(e))
    }

    /// H1 (T43): every definition on the group's edit site, the group's own
    /// first (an alias or `!reference` gives one scalar several names).
    fn defs_at(&self, g: &Group) -> Vec<DefId> {
        let key = (g.site.file, g.site.span.start);
        let others = self.defs_at.get(&key).into_iter().flatten();
        let others = others.copied().filter(|&d| Some(d) != g.def);
        g.def.into_iter().chain(others).collect()
    }
}

/// One sharing outcome of a group (`Skip` carries the reason text and class).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every use of the group is `off` (VD35): alone.
    Off(Skip),
    /// Rules 1 and 4: different artifacts.
    Conflict(Skip),
    /// The definition is not in the run's files.
    Context(Skip),
    /// The group's mark: computed or frozen tail.
    Marked(Skip),
    /// Rule 2b: a use that cannot be composed reads the definition.
    Unresolvable(Skip),
    /// Rule 2: another reader of the definition.
    AlsoUsed(Skip),
    /// VD35: the uses are pinned in different styles.
    Styles(Skip),
    /// Case E: a use whose include was not read (its VD5 reason).
    Unseen(Skip),
}

impl Outcome {
    pub fn skip(&self) -> &Skip {
        match self {
            Outcome::Off(s)
            | Outcome::Conflict(s)
            | Outcome::Context(s)
            | Outcome::Marked(s)
            | Outcome::Unresolvable(s)
            | Outcome::AlsoUsed(s)
            | Outcome::Styles(s)
            | Outcome::Unseen(s) => s,
        }
    }
}

/// The sharing outcomes of one group, every one that applies, in VD38
/// order: all-off alone; then the conflict (rule 1 or 4); the context
/// skip; the mark; rule 2b; rule 2; the styles (VD35).
pub fn check<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<Outcome> {
    check_cases(s, r, g).into_iter().map(|(o, _)| o).collect()
}

/// [`check`] with each outcome's resolve-anyway case (V §5.9; D413): rule 1
/// and the styles are A, rules 2b and 2 B, a definition outside the run C
/// (D if it is in a followed file, D491), a lent use of a definition group
/// E (D490); every other outcome (rule 4, all-off, the mark, D378's site
/// checks, a use site outside the run) is none.
pub fn check_cases<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Vec<(Outcome, Option<AnywayCase>)> {
    use AnywayCase::{
        DifferentArtifacts as A, FollowedDefinition as D, OtherReaders as B, OutsideRun as C,
        UnseenInclude as E,
    };
    if let Some(off) = all_off(s, g) {
        return vec![(Outcome::Off(off), None)];
    }
    let case = |c| move |skip| (skip, c);
    // H1 (T43): the rules read every definition and every use at the site,
    // so the outcome does not depend on which use comes first.
    let ds = r.defs_at(g);
    let name = ds.first().copied();
    let mut out = Vec::new();
    let conflict = conflict(s, r, g, &ds);
    out.extend(conflict.map(|(skip, c)| (Outcome::Conflict(skip), c)));
    // D491: a definition in a followed file is case D, else C.
    let outside = name.map(|_| if g.site.file.is_external() { D } else { C });
    let context = context(s, g, name).map(case(outside));
    out.extend(context.map(|(skip, c)| (Outcome::Context(skip), c)));
    out.extend(g.mark.clone().map(|skip| (Outcome::Marked(skip), None)));
    let failed = rule2b(s, r, &ds).map(case(Some(B)));
    let failed = failed.or_else(|| site_failed(s, r, g).map(case(None)));
    out.extend(failed.map(|(skip, c)| (Outcome::Unresolvable(skip), c)));
    let other = rule2(s, r, g, &ds).map(case(Some(B)));
    let other = other.or_else(|| site_other(s, r, g).map(case(None)));
    out.extend(other.map(|(skip, c)| (Outcome::AlsoUsed(skip), c)));
    let styles = name.and_then(|d| styles(s, g, d));
    out.extend(styles.map(|skip| (Outcome::Styles(skip), Some(A))));
    // D490: case E, last: the first lent use's VD5 reason (a definition group).
    let unseen = g.uses.iter().find_map(|&u| s.seen[u].unseen.clone());
    out.extend(
        unseen
            .filter(|_| name.is_some())
            .map(|skip| (Outcome::Unseen(skip), Some(E))),
    );
    out
}

/// The uses at the group's edit site, in project order (D378).
fn at_site<'r>(r: &'r Reach, g: &Group) -> impl Iterator<Item = usize> + 'r {
    r.sites
        .get(&(g.site.file, g.site.span.start))
        .into_iter()
        .flatten()
        .copied()
}

/// `the reference is also used in <context><why>` (D378).
fn also_in<T>(u: &Use<T>, why: &str) -> Skip {
    let context = clip(&u.context, NAME_MAX);
    let text = format!("the reference is also used in {context}{why}");
    Skip::new(ReasonClass::Shared, text)
}

/// Rule 2b at a use site (D378; review M1, VD37): the site's first failed use.
fn site_failed<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Option<Skip> {
    let p = s.project;
    at_site(r, g).find_map(|i| {
        let f = p.uses[i].value.as_ref().err()?;
        let why = format!(
            ", which cannot be resolved ({})",
            clip(&f.reason.text, TEXT_MAX)
        );
        Some(also_in(&p.uses[i], &why))
    })
}

/// Rule 2 at a use site (D378; review M1, VD35): the site's first dropped
/// or `off` composed use, which must not change as a side effect.
fn site_other<T>(s: &Scene<T>, r: &Reach, g: &Group) -> Option<Skip> {
    let p = s.project;
    at_site(r, g).find_map(|i| {
        p.uses[i].value.as_ref().ok()?;
        let seen = &s.seen[i];
        let off = || {
            seen.off
                .as_ref()
                .map(|rule| format!("pinning off by {rule}"))
        };
        let what = seen.dropped.clone().or_else(off)?;
        Some(also_in(&p.uses[i], &format!(" ({what})")))
    })
}

/// Rule 1 for a group on a definition (case A), rule 4 for a use-site
/// group (no case).
fn conflict<T>(
    s: &Scene<T>,
    r: &Reach,
    g: &Group,
    ds: &[DefId],
) -> Option<(Skip, Option<AnywayCase>)> {
    match ds.first() {
        Some(&d) => rule1(s, r, g, ds, d).map(|skip| (skip, Some(AnywayCase::DifferentArtifacts))),
        None => rule4(s, g).map(|skip| (skip, None)),
    }
}

/// VD11-adjacent context skip (S12): the edit site is outside the run (V §7;
/// a use-site group too, L2); in a followed file, row 45b (D503).
fn context<T>(s: &Scene<T>, g: &Group, name: Option<DefId>) -> Option<Skip> {
    if (s.in_run)(g.site.file) {
        return None;
    }
    let file = clip(&(s.display)(g.site.file), TEXT_MAX);
    let what = match name {
        Some(d) => format!("{} is defined", dollar(s.project, d)),
        None => "the reference is".to_string(),
    };
    // D503 (row 45b): a followed file is read only; V1e-1c's case D pins it.
    let text = match g.site.file.is_external() {
        true => format!("{what} in {file}, an external include (read only)"),
        false => format!("{what} in {file}, which is not in this run's files"),
    };
    Some(Skip::new(ReasonClass::Outside, text))
}

/// VD35: the group's decided styles differ; one entry per style, in first-use order.
fn styles<T>(s: &Scene<T>, g: &Group, d: DefId) -> Option<Skip> {
    let mut firsts: Vec<(&str, usize)> = Vec::new();
    for &i in &g.uses {
        let Some(style) = s.seen[i].style.as_deref() else {
            continue;
        };
        if !firsts.iter().any(|(seen, _)| *seen == style) {
            firsts.push((style, i));
        }
    }
    if firsts.len() < 2 {
        return None;
    }
    let entries: Vec<String> = firsts
        .iter()
        .map(|(style, i)| format!("{style} ({})", loc(s, *i)))
        .collect();
    Some(Skip::new(
        ReasonClass::Shared,
        format!(
            "{} is pinned in different styles by its uses: {}",
            dollar(s.project, d),
            listed(&entries)
        ),
    ))
}

/// Rule 4 (V §5.6 rule 4, row 35b): a use-site group whose uses resolve to
/// different artifacts, one per job (`<ref> (<context>)`).
fn rule4<T>(s: &Scene<T>, g: &Group) -> Option<Skip> {
    let p = s.project;
    let reads: Vec<usize> = g
        .uses
        .iter()
        .copied()
        .filter(|&i| s.seen[i].off.is_none())
        .collect();
    let firsts = per_artifact(s, &reads);
    if firsts.len() < 2 {
        return None;
    }
    // Every use reads one site, so each entry is the job's composed ref (H2).
    let entries: Vec<String> = firsts
        .iter()
        .map(|&i| {
            let u = &p.uses[i];
            // D502: followed text shows as the use site written.
            let composed = || u.value.as_ref().map_or(String::new(), Composed::text);
            let text = s.seen[i].shown.clone().or_text(composed);
            format!("{} ({})", clip(&text, TEXT_MAX), clip(&u.context, NAME_MAX))
        })
        .collect();
    Some(Skip::new(
        ReasonClass::Shared,
        format!(
            "resolves to different artifacts per job: {}",
            listed(&entries)
        ),
    ))
}

/// Rule 2b (V §5.6, VD37): the first use that cannot be composed and reads
/// one of `ds` blocks them, with the reason the use gives.
fn rule2b<T>(s: &Scene<T>, r: &Reach, ds: &[DefId]) -> Option<Skip> {
    let p = s.project;
    let fails = ds.iter().flat_map(|&d| {
        let reads = r.failed.get(&d).into_iter().flatten();
        reads.map(move |&i| (i, d))
    });
    let (i, d) = fails.min_by_key(|&(i, _)| use_key(&p.uses[i]))?;
    let Err(f) = &p.uses[i].value else {
        return None;
    };
    Some(Skip::new(
        ReasonClass::Shared,
        format!(
            "{} is also used at {}, which cannot be resolved ({})",
            dollar(p, d),
            loc(s, i),
            clip(&f.reason.text, TEXT_MAX)
        ),
    ))
}

/// Rule 2 (V §5.6 rule 2, VD11): the first other reader of one of `ds` in
/// `(file, line, span.start)` order: an occurrence (waived by an explicit
/// use of the group only when it reads the group's value, F4), a dropped
/// use or an `off` use.
fn rule2<T>(s: &Scene<T>, r: &Reach, g: &Group, ds: &[DefId]) -> Option<Skip> {
    let p = s.project;
    // M1 (T39c): an `image-paths` literal at the edit site declares the
    // group's value an image as an explicit use does (it is no use: no `$`).
    let declared = p.declared.contains(&(g.site.file, g.site.span.start));
    let explicit = declared || g.uses.iter().any(|&i| p.uses[i].explicit);
    let whole = explicit && reads_whole(p, g, ds);
    let mut cands: Vec<(Site, String, DefId)> = Vec::new();
    for &d in ds {
        for &o in r.occ.get(&d).into_iter().flatten() {
            let o = &p.occurrences[o];
            if !(explicit && r.same_value(o, g, ds, whole)) {
                cands.push((o.at.clone(), o.what.clone(), d));
            }
        }
        for &i in r.uses.get(&d).into_iter().flatten() {
            let what = match (&s.seen[i].dropped, &s.seen[i].off) {
                (Some(dropped), _) => dropped.clone(),
                (None, Some(rule)) => format!("pinning off by {rule}"),
                (None, None) => continue,
            };
            cands.push((p.uses[i].at.clone(), what, d));
        }
    }
    let (at, what, d) = cands.into_iter().min_by_key(|(at, ..)| site_key(at))?;
    let what = clip(&what, TEXT_MAX);
    Some(Skip::new(
        ReasonClass::Shared,
        format!(
            "{} is also used at {} ({what})",
            dollar(p, d),
            loc_at(s, &at)
        ),
    ))
}

/// F4: every use of `g` reads one of `ds` (the definitions on the edit
/// site) whole: the value it composes is that definition's value.
fn reads_whole<T>(p: &Project<T>, g: &Group, ds: &[DefId]) -> bool {
    g.uses.iter().all(|&i| match &p.uses[i].value {
        Ok(c) => whole_chain(&c.parts, ds),
        Err(_) => false,
    })
}

/// H2 (T35b, VD11): `parts` is one pure `Var` chain ending in a definition
/// of `ds` whose value is one `Literal`: no other `Var`, `Computed` or
/// `Literal` on the way (text equality is not wholeness: an empty `$PFX`
/// in one scope is another prefix in the next).
fn whole_chain(parts: &[Part], ds: &[DefId]) -> bool {
    match parts {
        [Part::Var { def, parts }] if ds.contains(def) => {
            matches!(parts.as_slice(), [Part::Literal { .. }])
        }
        [Part::Var { parts, .. }] => whole_chain(parts, ds),
        _ => false,
    }
}

/// `pinning off by <rule>` of the group's first use, when every use is off.
fn all_off<T>(s: &Scene<T>, g: &Group) -> Option<Skip> {
    let first = g.uses.first().and_then(|&i| s.seen[i].off.clone())?;
    g.uses
        .iter()
        .all(|&i| s.seen[i].off.is_some())
        .then(|| Skip::new(ReasonClass::Off, format!("pinning off by {first}")))
}

/// Rule 1 (V §5.6): the non-dropped, non-`off` reads of every definition
/// on the site, and the group's uses, share one artifact and one tail site
/// (named by `d`, the first definition).
fn rule1<T>(s: &Scene<T>, r: &Reach, g: &Group, ds: &[DefId], d: DefId) -> Option<Skip> {
    let p = s.project;
    let reads = ds.iter().flat_map(|d| r.uses.get(d).into_iter().flatten());
    let mut reads: Vec<usize> = (reads.chain(&g.uses).copied())
        .filter(|&i| s.seen[i].dropped.is_none() && s.seen[i].off.is_none())
        .collect();
    reads.sort_by_key(|&i| (use_key(&p.uses[i]), i));
    reads.dedup();
    let firsts = per_artifact(s, &reads);
    if firsts.len() < 2 {
        return None;
    }
    let entries: Vec<String> = firsts.iter().map(|&i| entry(s, i)).collect();
    Some(Skip::new(
        ReasonClass::Shared,
        format!(
            "{} is used for different artifacts: {}",
            dollar(p, d),
            listed(&entries)
        ),
    ))
}

/// The first use of each distinct `identity`, in `reads` order (L1).
fn per_artifact<T>(s: &Scene<T>, reads: &[usize]) -> Vec<usize> {
    let mut keys = Vec::new();
    let mut firsts = Vec::new();
    for &i in reads {
        let key = identity(s, i);
        if !keys.contains(&key) {
            keys.push(key);
            firsts.push(i);
        }
    }
    firsts
}

/// A use's artifact (`Seen.artifact`, else its composed text) and tail site.
fn identity<T>(s: &Scene<T>, i: usize) -> Option<(String, FileId, usize)> {
    let u = &s.project.uses[i];
    let c = u.value.as_ref().ok()?;
    let (site, _, _) = tail_site(s.project, u, c);
    let text = s.seen[i].artifact.clone().unwrap_or_else(|| c.text());
    Some((text, site.file, site.span.start))
}

/// A list entry: `<ref> (f:l)`; only `f:l` for a use sited in a followed
/// file, and followed text as the use site written (D502).
fn entry<T>(s: &Scene<T>, i: usize) -> String {
    let u = &s.project.uses[i];
    let as_written = || {
        u.value
            .as_ref()
            .map_or(String::new(), |c| written(s.project, c))
    };
    let written = match s.seen[i].shown.clone() {
        Shown::SiteOnly(_) => return loc(s, i),
        shown => shown.or_text(as_written),
    };
    format!("{} ({})", clip(&written, TEXT_MAX), loc(s, i))
}

/// `f:l` of a use: the file's display and its 1-based line.
fn loc<T>(s: &Scene<T>, i: usize) -> String {
    loc_at(s, &s.project.uses[i].at)
}

fn loc_at<T>(s: &Scene<T>, at: &Site) -> String {
    format!("{}:{}", clip(&(s.display)(at.file), TEXT_MAX), at.line + 1)
}

/// A composed value as written: literals as they are, definitions as `$NAME`.
fn written<T>(p: &Project<T>, c: &Composed) -> String {
    c.parts
        .iter()
        .map(|part| match part {
            Part::Literal { text, .. } => text.clone(),
            Part::Var { def, .. } => dollar(p, *def),
            Part::Computed { name, .. } => format!("${name}"),
        })
        .collect()
}

fn dollar<T>(p: &Project<T>, d: DefId) -> String {
    let name = def_of(p, d).map_or("?", |d| d.name.as_str());
    format!("${}", clip(name, NAME_MAX))
}

/// The first two entries, then `, … +n` for the rest.
fn listed(entries: &[String]) -> String {
    let mut out = entries
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let rest = entries.len().saturating_sub(2);
    if rest > 0 {
        out.push_str(&format!(", … +{rest}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::origin::{Definition, Failed, Occurrence, Part};
    use std::collections::BTreeSet;

    /// A site by line and column: `span.start = line * 100 + col`.
    fn site(file: u32, line: usize, col: usize) -> Site {
        let start = line * 100 + col;
        Site {
            file: FileId(file),
            line,
            span: start..start + 1,
            verbatim: None,
            comment_ok: false,
        }
    }

    fn lit(file: u32, line: usize, col: usize, text: &str) -> Part {
        Part::Literal {
            at: site(file, line, col),
            range: 0..text.len(),
            text: text.to_string(),
        }
    }

    fn var(def: u32, parts: Vec<Part>) -> Part {
        Part::Var {
            def: DefId(def),
            parts,
        }
    }

    /// A small project builder: definitions sit at column 0 of their line,
    /// and their value is a literal at that site.
    #[derive(Default)]
    struct Fx {
        p: Project<()>,
        seen: Vec<Seen>,
    }

    impl Fx {
        fn def(&mut self, name: &str, file: u32, line: usize) -> u32 {
            let id = self.p.defs.len() as u32;
            self.p.defs.push(Definition {
                id: DefId(id),
                name: name.to_string(),
                at: site(file, line, 0),
                scope: String::new(),
                frozen: None,
            });
            id
        }

        fn push(
            &mut self,
            file: u32,
            line: usize,
            col: usize,
            value: Result<Composed, Failed>,
        ) -> usize {
            self.p.uses.push(Use {
                kind: "image",
                at: site(file, line, col),
                context: String::new(),
                value,
                explicit: false,
                target: (),
            });
            self.seen.push(Seen::default());
            self.p.uses.len() - 1
        }

        fn use_(&mut self, file: u32, line: usize, col: usize, parts: Vec<Part>) -> usize {
            self.push(file, line, col, Ok(Composed { parts }))
        }

        fn failed(&mut self, file: u32, line: usize, col: usize, defs: &[u32]) -> usize {
            let failed = Failed {
                reason: Skip::new(
                    ReasonClass::UnknownValue,
                    "$CI_COMMIT_TAG is set at run time",
                ),
                defs: defs.iter().map(|d| DefId(*d)).collect(),
                as_seen: None,
                refused: None,
            };
            self.push(file, line, col, Err(failed))
        }
    }

    #[test]
    fn groups_by_tail_site() {
        let mut f = Fx::default();
        let d = f.def("GO_IMAGE", 0, 5);
        let a = f.use_(0, 10, 4, vec![var(d, vec![lit(0, 5, 0, "golang:1.22")])]);
        let b = f.use_(0, 20, 4, vec![var(d, vec![lit(0, 5, 0, "golang:1.22")])]);
        let gs = groups(&f.p, &f.seen);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].site, site(0, 5, 0));
        assert_eq!(gs[0].def, Some(DefId(d)));
        assert_eq!(gs[0].uses, vec![a, b]);
    }

    #[test]
    fn group_class_strongest() {
        let mut f = Fx::default();
        let d = f.def("TAG", 0, 5);
        let a = f.use_(0, 10, 4, vec![var(d, vec![lit(0, 5, 0, "1.0")])]);
        let b = f.use_(
            0,
            20,
            4,
            vec![lit(0, 20, 4, "app:"), var(d, vec![lit(0, 5, 0, "1.0")])],
        );
        let gs = groups(&f.p, &f.seen);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].class, Class::VariablePart);
        assert_eq!(gs[0].uses, vec![a, b]);
    }

    #[test]
    fn err_uses_form_no_group() {
        let mut f = Fx::default();
        let d = f.def("V", 0, 5);
        f.failed(0, 10, 4, &[d]);
        assert!(groups(&f.p, &f.seen).is_empty());
    }

    #[test]
    fn dropped_uses_form_no_group() {
        let mut f = Fx::default();
        let d = f.def("V", 0, 5);
        f.use_(0, 10, 4, vec![var(d, vec![lit(0, 5, 0, "1")])]);
        f.seen[0].dropped = Some("ignored".to_string());
        assert!(groups(&f.p, &f.seen).is_empty());
    }

    #[test]
    fn use_site_literal_group_has_no_def() {
        // Row 35b's shape: one site evaluated in two jobs.
        let mut f = Fx::default();
        let a = f.use_(0, 30, 4, vec![lit(0, 30, 4, "app:x-alpine")]);
        let b = f.use_(0, 30, 4, vec![lit(0, 30, 4, "app:x-alpine")]);
        f.p.uses[a].context = "job a".to_string();
        f.p.uses[b].context = "job b".to_string();
        let gs = groups(&f.p, &f.seen);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].def, None);
        assert_eq!(gs[0].class, Class::Literal);
        assert_eq!(gs[0].uses, vec![a, b]);
    }
    fn computed(name: &str, value: &str) -> Part {
        Part::Computed {
            name: name.to_string(),
            value: value.to_string(),
        }
    }

    #[test]
    fn computed_tail_marked() {
        let mut f = Fx::default();
        let a = f.use_(
            0,
            10,
            4,
            vec![lit(0, 10, 4, "reg/"), computed("CI_COMMIT_SHA", "abc")],
        );
        let gs = groups(&f.p, &f.seen);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].site, site(0, 10, 4));
        assert_eq!(gs[0].uses, vec![a]);
        assert_eq!(
            gs[0].mark,
            Some(Skip::new(
                ReasonClass::UnknownValue,
                "the reference ends in $CI_COMMIT_SHA (computed; nothing to edit)"
            ))
        );
    }

    #[test]
    fn computed_tail_via_def_keyed_at_def() {
        let mut f = Fx::default();
        let d = f.def("SHA", 0, 5);
        f.p.defs[d as usize].at = site(0, 5, 0);
        f.use_(
            0,
            10,
            4,
            vec![var(d, vec![computed("CI_COMMIT_SHA", "abc")])],
        );
        let gs = groups(&f.p, &f.seen);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].site, site(0, 5, 0));
        assert_eq!(gs[0].def, Some(DefId(d)));
        assert!(gs[0].mark.is_some());
    }

    /// N2 (T37): a mark of any use of the site marks the group, not only the
    /// first use's (`SHA`'s value is a literal in one scope, computed in another).
    #[test]
    fn group_mark_from_any_use() {
        let mut f = Fx::default();
        let d = f.def("SHA", 0, 5);
        f.use_(0, 10, 4, vec![var(d, vec![lit(0, 5, 0, "abc")])]);
        f.use_(
            0,
            20,
            4,
            vec![var(d, vec![computed("CI_COMMIT_SHA", "abc")])],
        );
        let gs = groups(&f.p, &f.seen);
        assert_eq!(gs.len(), 1);
        assert!(gs[0].mark.is_some());
    }

    #[test]
    fn frozen_tail_marked() {
        // Row 34's shape: the tail definition is frozen; its reason stays.
        let mut f = Fx::default();
        let d = f.def("TAG", 0, 5);
        let frozen = Skip::new(
            ReasonClass::Frozen,
            "the definition is in a place the tool must not edit",
        );
        f.p.defs[d as usize].frozen = Some(frozen.clone());
        f.use_(0, 10, 4, vec![var(d, vec![lit(0, 5, 0, "1.0")])]);
        let gs = groups(&f.p, &f.seen);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].mark, Some(frozen));
    }

    const FILES: [&str; 3] = [".gitlab-ci.yml", "ci/build.yml", "ctx.yml"];

    /// A followed file (V1e-1a): its id and its label.
    const EXT: u32 = FileId::EXTERNAL_BASE;
    const LABEL: &str = "teama/ci-lib:vars.yml";
    const MARKER: &str = "glpat-secret::";

    fn in_run(f: FileId) -> bool {
        f.0 != 2 && !f.is_external()
    }

    fn display(f: FileId) -> String {
        FILES.get(f.0 as usize).map_or(LABEL, |d| d).to_string()
    }

    fn scene(f: &Fx) -> Scene<'_, ()> {
        Scene {
            project: &f.p,
            seen: &f.seen,
            in_run: &in_run,
            display: &display,
        }
    }

    /// The outcome texts of every group, in group order. Every fixture also
    /// checks that `check` is the projection of `check_cases` (D413).
    fn outcome_texts(f: &Fx) -> Vec<String> {
        let scene = scene(f);
        let r = Reach::new(&f.p);
        let gs = groups(&f.p, &f.seen);
        for g in &gs {
            let tagged = check_cases(&scene, &r, g).into_iter().map(|(o, _)| o);
            assert_eq!(check(&scene, &r, g), tagged.collect::<Vec<_>>());
        }
        gs.iter()
            .flat_map(|g| check(&scene, &r, g))
            .map(|o| o.skip().text.to_string())
            .collect()
    }

    fn occ(f: &mut Fx, def: u32, file: u32, line: usize, what: &str) {
        f.p.occurrences.push(Occurrence {
            def: DefId(def),
            at: site(file, line, 4),
            what: what.to_string(),
            opaque: false,
        });
    }

    const OFF: &str = "pin.rules[0] in repo";

    fn tag_fx() -> (Fx, u32) {
        let mut f = Fx::default();
        let d = f.def("TAG", 0, 5);
        (f, d)
    }

    /// `image: <prefix>$TAG` at `line`; TAG's value is `1.0` at line 5. An
    /// empty prefix is no part (as the model composes `$TAG`; H2, T35b).
    fn tag_use(f: &mut Fx, tag: u32, line: usize, prefix: &str) -> usize {
        let prefix = (!prefix.is_empty()).then(|| lit(0, line, 4, prefix));
        let parts = prefix
            .into_iter()
            .chain([var(tag, vec![lit(0, 5, 0, "1.0")])]);
        f.use_(0, line, 4, parts.collect())
    }

    #[test]
    fn rule1_same_artifact_no_outcome() {
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "");
        tag_use(&mut f, d, 20, "");
        assert!(outcome_texts(&f).is_empty());
    }

    #[test]
    fn rule1_different_artifacts() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "reg/app:");
        let b = tag_use(&mut f, d, 20, "reg/worker:");
        f.seen[a].artifact = Some("reg/app:1.0".to_string());
        f.seen[b].artifact = Some("reg/worker:1.0".to_string());
        assert_eq!(
            outcome_texts(&f),
            vec![
                "$TAG is used for different artifacts: reg/app:$TAG (.gitlab-ci.yml:11), reg/worker:$TAG (.gitlab-ci.yml:21)"
            ]
        );
    }

    #[test]
    fn rule1_other_tail_conflicts() {
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        let parts = vec![
            lit(0, 20, 4, "app:"),
            var(d, vec![lit(0, 5, 0, "1.0")]),
            lit(0, 20, 20, "-alpine"),
        ];
        f.use_(0, 20, 4, parts);
        assert_eq!(
            outcome_texts(&f),
            vec![
                "$TAG is used for different artifacts: app:$TAG (.gitlab-ci.yml:11), app:$TAG-alpine (.gitlab-ci.yml:21)"
            ]
        );
    }

    #[test]
    fn rule1_plus_n() {
        let (mut f, d) = tag_fx();
        for (line, prefix) in [(10, "a1:"), (20, "a2:"), (30, "a3:"), (40, "a4:")] {
            tag_use(&mut f, d, line, prefix);
        }
        assert_eq!(
            outcome_texts(&f),
            vec![
                "$TAG is used for different artifacts: a1:$TAG (.gitlab-ci.yml:11), a2:$TAG (.gitlab-ci.yml:21), … +2"
            ]
        );
    }

    #[test]
    fn rule1_one_entry_per_artifact() {
        // T37 L1: reads a, a, b list a and b, not a twice and `+1`.
        let (mut f, d) = tag_fx();
        for (line, prefix) in [(10, "a:"), (20, "a:"), (30, "b:")] {
            tag_use(&mut f, d, line, prefix);
        }
        assert_eq!(
            outcome_texts(&f),
            vec![
                "$TAG is used for different artifacts: a:$TAG (.gitlab-ci.yml:11), b:$TAG (.gitlab-ci.yml:31)"
            ]
        );
    }

    #[test]
    fn rule1_artifact_identity() {
        // Equal artifacts, different spellings: one artifact.
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "alpine:");
        let b = tag_use(&mut f, d, 20, "docker.io/library/alpine:");
        f.seen[a].artifact = Some("docker.io/library/alpine:1.0".to_string());
        f.seen[b].artifact = Some("docker.io/library/alpine:1.0".to_string());
        assert!(outcome_texts(&f).is_empty());
    }

    #[test]
    fn rule1_off_uses_not_compared() {
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 20, "lib:");
        f.seen[b].off = Some("pin.rules[0] in repo".to_string());
        // No artifact conflict (rule 1); the off use is rule 2's reader (T13).
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:21 (pinning off by pin.rules[0] in repo)"]
        );
    }
    #[test]
    fn all_off_only_outcome() {
        // Row 66 / S16: every use off is the only outcome, even with a conflict
        // from two other readers of TAG (their group is not this one).
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 20, "lib:");
        f.seen[a].off = Some("pin.rules[0] in repo".to_string());
        f.seen[b].off = Some("pin.rules[0] in repo".to_string());
        let beta = vec![
            lit(0, 30, 4, "x"),
            var(d, vec![lit(0, 5, 0, "1.0")]),
            lit(0, 30, 20, "-beta"),
        ];
        let gamma = vec![
            lit(0, 40, 4, "y"),
            var(d, vec![lit(0, 5, 0, "1.0")]),
            lit(0, 40, 20, "-gamma"),
        ];
        f.use_(0, 30, 4, beta);
        f.use_(0, 40, 4, gamma);
        assert_eq!(
            outcome_texts(&f),
            vec!["pinning off by pin.rules[0] in repo"]
        );
    }

    /// E10: all-off needs every use off; one use still on keeps the group out
    /// of the all-off outcome.
    #[test]
    fn mixed_off_group_is_not_all_off() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "app:");
        tag_use(&mut f, d, 20, "lib:");
        f.seen[a].off = Some("pin.rules[0] in repo".to_string());
        assert!(
            !outcome_texts(&f)
                .iter()
                .any(|t| t.starts_with("pinning off")),
            "{:?}",
            outcome_texts(&f)
        );
    }

    #[test]
    fn all_off_rule_of_first_use() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 20, "lib:");
        f.seen[a].off = Some("pin.rules[1] in repo".to_string());
        f.seen[b].off = Some("pin.rules[0] in repo".to_string());
        assert_eq!(
            outcome_texts(&f),
            vec!["pinning off by pin.rules[1] in repo"]
        );
    }
    #[test]
    fn rule2_first_in_file_order() {
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        occ(&mut f, d, 1, 9, "read by script:");
        occ(&mut f, d, 0, 3, "pushed by script:");
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:4 (pushed by script:)"]
        );
    }

    /// VD11: the explicit use reads TAG whole, so the script reads the
    /// value the group pins: waived.
    #[test]
    fn rule2_explicit_waives_occurrences() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "");
        f.p.uses[a].explicit = true;
        occ(&mut f, d, 0, 3, "pushed by script:");
        assert!(outcome_texts(&f).is_empty());
    }

    /// S-H1 (T39f): an opaque occurrence (a forwarded variable, a stopped
    /// scan at the definition's own site) is never waived, whole or not.
    #[test]
    fn rule2_explicit_keeps_opaque_occurrences() {
        let stopped = "the occurrence scan stopped at its limit";
        for (line, what) in [
            (Some(3), "forwarded to child pipeline c.yml"),
            (None, stopped),
        ] {
            let (mut f, d) = tag_fx();
            let a = tag_use(&mut f, d, 10, "");
            f.p.uses[a].explicit = true;
            let at = match line {
                None => f.p.defs[d as usize].at.clone(),
                Some(l) => site(0, l, 4),
            };
            let (def, what, opaque) = (DefId(d), what.to_string(), true);
            f.p.occurrences.push(Occurrence {
                def,
                at,
                what,
                opaque,
            });
            let l = line.map_or(6, |l| l + 1);
            let why = format!(
                "$TAG is also used at .gitlab-ci.yml:{l} ({})",
                f.p.occurrences[0].what
            );
            assert_eq!(outcome_texts(&f), vec![why]);
        }
    }

    /// F4: the explicit use composes `app:1.0`, the script reads `1.0`: a
    /// reader of another value is never waived.
    #[test]
    fn rule2_explicit_other_value_reader_refuses() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "app:");
        f.p.uses[a].explicit = true;
        occ(&mut f, d, 0, 3, "pushed by script:");
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:4 (pushed by script:)"]
        );
    }

    /// F4: a reader through the definition at the explicit use's own scalar
    /// (`$E`, read only through the environment) reads the use's value:
    /// waived when the use reads TAG whole.
    #[test]
    fn rule2_explicit_reader_through_use_waived() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "");
        f.p.uses[a].explicit = true;
        occ(&mut f, d, 0, 10, "$E, read only through the environment");
        assert!(outcome_texts(&f).is_empty());
    }

    /// H2 (T35b): the same reader of a use that composes `app:$TAG` is not
    /// waived: in its own scope a part of the use may read another value.
    #[test]
    fn rule2_explicit_reader_through_not_whole_use_refuses() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "app:");
        f.p.uses[a].explicit = true;
        occ(&mut f, d, 0, 10, "$E, read only through the environment");
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:11 ($E, read only through the environment)"]
        );
    }

    /// H2 (T35b, P2/P2B): text-equal is not whole. A use `$PFX$TAG` with an
    /// empty `PFX`, or `$TAG` whose value holds `$PFX`, does not waive.
    #[test]
    fn rule2_explicit_whole_is_structural() {
        for inner in [false, true] {
            let (mut f, d) = tag_fx();
            let pfx = f.def("PFX", 0, 4);
            let empty = var(pfx, vec![]);
            let tag = |parts| var(d, parts);
            let parts = match inner {
                false => vec![empty, tag(vec![lit(0, 5, 0, "1.0")])],
                true => vec![tag(vec![empty, lit(0, 5, 0, "1.0")])],
            };
            let a = f.use_(0, 10, 4, parts);
            f.p.uses[a].explicit = true;
            occ(&mut f, d, 0, 3, "pushed by script:");
            assert_eq!(
                outcome_texts(&f),
                vec!["$TAG is also used at .gitlab-ci.yml:4 (pushed by script:)"],
                "inner {inner}"
            );
        }
    }

    /// F4: a reader through another definition (`$E`) reads E's value,
    /// which the group's uses do not show: never waived.
    #[test]
    fn rule2_explicit_reader_through_other_definition_refuses() {
        let (mut f, d) = tag_fx();
        let e = f.def("E", 0, 7);
        let a = tag_use(&mut f, d, 10, "");
        f.p.uses[a].explicit = true;
        f.p.occurrences.push(Occurrence {
            def: DefId(d),
            at: f.p.defs[e as usize].at.clone(),
            what: "$E".to_string(),
            opaque: false,
        });
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:8 ($E)"]
        );
    }

    #[test]
    fn rule2_explicit_keeps_off_uses() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "");
        f.p.uses[a].explicit = true;
        let b = tag_use(&mut f, d, 20, "");
        f.seen[b].off = Some(OFF.to_string());
        occ(&mut f, d, 0, 3, "pushed by script:");
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:21 (pinning off by pin.rules[0] in repo)"]
        );
    }

    #[test]
    fn rule2_dropped_use_is_reader() {
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 30, "lib:");
        f.seen[b].dropped = Some("ignored".to_string());
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:31 (ignored)"]
        );
    }

    #[test]
    fn rule2_mixed_off() {
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 20, "lib:");
        f.seen[b].off = Some(OFF.to_string());
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is also used at .gitlab-ci.yml:21 (pinning off by pin.rules[0] in repo)"]
        );
    }

    #[test]
    fn rule2_not_for_use_site_groups() {
        // A use-site literal is read only by its own site (rule 4): no rule 2.
        let (mut f, d) = tag_fx();
        f.use_(0, 30, 4, vec![lit(0, 30, 4, "app:x-alpine")]);
        occ(&mut f, d, 0, 3, "pushed by script:");
        assert!(outcome_texts(&f).is_empty());
    }
    #[test]
    fn rule2b_text() {
        // S20: `$V-$CI_COMMIT_TAG` cannot be composed; `$V` is blocked by it.
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "reg/app:");
        f.failed(0, 20, 4, &[d]);
        assert_eq!(
            outcome_texts(&f),
            vec![
                "$TAG is also used at .gitlab-ci.yml:21, which cannot be resolved ($CI_COMMIT_TAG is set at run time)"
            ]
        );
    }

    #[test]
    fn rule2b_not_compared_by_rule1() {
        // The failed use has no artifact: rule 1 compares only composed uses.
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "reg/app:");
        f.failed(0, 20, 4, &[d]);
        assert!(
            outcome_texts(&f)
                .iter()
                .all(|t| !t.contains("different artifacts"))
        );
    }
    /// One use-site literal evaluated in one job: `(job, artifact)`.
    fn site_use(f: &mut Fx, text: &str, job: &str, artifact: &str) -> usize {
        let i = f.use_(0, 30, 4, vec![lit(0, 30, 4, text)]);
        f.p.uses[i].context = job.to_string();
        f.seen[i].artifact = Some(artifact.to_string());
        i
    }

    /// `image: $REG/app:1.0` at line 30 in `job`, where the job's `REG` is
    /// `reg` (one definition per call): one use site, a composed ref per job.
    fn job_use(f: &mut Fx, reg: &str, job: &str) -> usize {
        let line = 40 + f.p.defs.len();
        let d = f.def("REG", 0, line);
        let parts = vec![
            var(d, vec![lit(0, line, 0, reg)]),
            // The literal sits on the use's scalar, as in the model (`at` is the scalar).
            lit(0, 30, 4, "/app:1.0"),
        ];
        let i = f.use_(0, 30, 4, parts);
        f.p.uses[i].context = job.to_string();
        i
    }

    #[test]
    fn rule4_text() {
        // S61 (f): each entry is the job's composed reference (T37 H2).
        let mut f = Fx::default();
        job_use(&mut f, "ra", "job a");
        job_use(&mut f, "rb", "job b");
        assert_eq!(
            outcome_texts(&f),
            vec!["resolves to different artifacts per job: ra/app:1.0 (job a), rb/app:1.0 (job b)"]
        );
    }

    /// D502 (VD62, S7): a rule-4 entry whose composed text holds followed
    /// text shows the use site as written (`Seen.shown`), never the text.
    #[test]
    fn rule4_reason_followed_as_written() {
        let mut f = Fx::default();
        job_use(&mut f, "ra", "job a");
        let d = f.def("REG", EXT, 1);
        let parts = vec![
            var(d, vec![lit(EXT, 1, 0, MARKER)]),
            lit(0, 30, 4, "/app:1.0"),
        ];
        let b = f.use_(0, 30, 4, parts);
        f.p.uses[b].context = "job b".to_string();
        f.seen[b].shown = Shown::AsWritten("$REG/app:1.0".to_string());
        assert_eq!(
            outcome_texts(&f),
            vec![
                "resolves to different artifacts per job: ra/app:1.0 (job a), $REG/app:1.0 (job b)"
            ]
        );
    }

    /// D502: a rule-1 entry of a use sited in a followed file is its
    /// `<label>:<line>` only, never the literal written there.
    #[test]
    fn rule1_entry_followed_site_label_only() {
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "reg/app:");
        let tag = var(d, vec![lit(0, 5, 0, "1.0")]);
        let b = f.use_(EXT, 3, 4, vec![lit(EXT, 3, 4, MARKER), tag]);
        f.seen[a].artifact = Some("reg/app:1.0".to_string());
        f.seen[b].artifact = Some("reg/other:1.0".to_string());
        f.seen[b].shown = Shown::SiteOnly(format!("{LABEL}:4"));
        assert_eq!(
            outcome_texts(&f),
            vec![format!(
                "$TAG is used for different artifacts: reg/app:$TAG (.gitlab-ci.yml:11), {LABEL}:4"
            )]
        );
    }

    #[test]
    fn rule4_one_entry_per_artifact() {
        // T37 L1: the first use of each artifact, so the conflict shows.
        let mut f = Fx::default();
        for (reg, job) in [("r1", "job a"), ("r1", "job b"), ("r2", "job c")] {
            job_use(&mut f, reg, job);
        }
        assert_eq!(
            outcome_texts(&f),
            vec!["resolves to different artifacts per job: r1/app:1.0 (job a), r2/app:1.0 (job c)"]
        );
    }

    /// M1 (D378): a use-site group whose site has a failed use is not pinned.
    #[test]
    fn site_failed_use_blocks() {
        let mut f = Fx::default();
        job_use(&mut f, "r1", "job a");
        let b = f.failed(0, 30, 4, &[]);
        f.p.uses[b].context = "job b".to_string();
        assert_eq!(
            outcome_texts(&f),
            vec![
                "the reference is also used in job b, which cannot be resolved ($CI_COMMIT_TAG is set at run time)"
            ]
        );
    }

    /// M1 (D378, VD35): a dropped or `off` use of the site must not change.
    #[test]
    fn site_dropped_or_off_use_blocks() {
        let mut f = Fx::default();
        job_use(&mut f, "r1", "job a");
        let b = job_use(&mut f, "r1", "job b");
        f.seen[b].dropped = Some("ignored".to_string());
        assert_eq!(
            outcome_texts(&f),
            vec!["the reference is also used in job b (ignored)"]
        );
        f.seen[b].dropped = None;
        f.seen[b].off = Some("pin.rules[0] in repo".to_string());
        assert_eq!(
            outcome_texts(&f),
            vec!["the reference is also used in job b (pinning off by pin.rules[0] in repo)"]
        );
    }

    /// Guard: other sites' failed or dropped uses do not block this site.
    #[test]
    fn site_other_sites_ignored() {
        let mut f = Fx::default();
        job_use(&mut f, "r1", "job a");
        f.failed(0, 31, 4, &[]);
        let c = f.use_(0, 32, 4, vec![lit(0, 32, 4, "lib:1")]);
        f.seen[c].dropped = Some("ignored".to_string());
        assert!(outcome_texts(&f).is_empty());
    }

    #[test]
    fn rule4_equal_artifacts_no_outcome() {
        // Equal artifacts, different spellings: one artifact per site.
        let mut f = Fx::default();
        site_use(
            &mut f,
            "alpine:3.20",
            "job a",
            "docker.io/library/alpine:3.20",
        );
        site_use(
            &mut f,
            "docker.io/library/alpine:3.20",
            "job b",
            "docker.io/library/alpine:3.20",
        );
        assert!(outcome_texts(&f).is_empty());
    }

    #[test]
    fn rule4_plus_n() {
        let mut f = Fx::default();
        for (reg, job) in [
            ("r1", "job a"),
            ("r2", "job b"),
            ("r3", "job c"),
            ("r4", "job d"),
        ] {
            job_use(&mut f, reg, job);
        }
        assert_eq!(
            outcome_texts(&f),
            vec![
                "resolves to different artifacts per job: r1/app:1.0 (job a), r2/app:1.0 (job b), … +2"
            ]
        );
    }
    /// TAG defined in ctx.yml (file 2, not in the run), frozen.
    fn ctx_tag() -> (Fx, u32) {
        let mut f = Fx::default();
        let d = f.def("TAG", 2, 5);
        (f, d)
    }

    fn ctx_use(f: &mut Fx, d: u32, line: usize, prefix: &str, artifact: &str) -> usize {
        let parts = vec![lit(0, line, 4, prefix), var(d, vec![lit(2, 5, 0, "1.0")])];
        let i = f.use_(0, line, 4, parts);
        f.seen[i].artifact = Some(artifact.to_string());
        i
    }

    #[test]
    fn outcomes_in_vd38_order() {
        let (mut f, d) = ctx_tag();
        f.p.defs[d as usize].frozen = Some(Skip::new(
            ReasonClass::Frozen,
            "the definition is in a place the tool must not edit",
        ));
        ctx_use(&mut f, d, 10, "reg/app:", "reg/app:1");
        ctx_use(&mut f, d, 20, "reg/worker:", "reg/worker:1");
        f.failed(0, 30, 4, &[d]);
        occ(&mut f, d, 0, 40, "pushed by script:");
        assert_eq!(
            outcome_texts(&f),
            vec![
                "$TAG is used for different artifacts: reg/app:$TAG (.gitlab-ci.yml:11), reg/worker:$TAG (.gitlab-ci.yml:21)",
                "$TAG is defined in ctx.yml, which is not in this run's files",
                "the definition is in a place the tool must not edit",
                "$TAG is also used at .gitlab-ci.yml:31, which cannot be resolved ($CI_COMMIT_TAG is set at run time)",
                "$TAG is also used at .gitlab-ci.yml:41 (pushed by script:)",
            ]
        );
    }

    #[test]
    fn conflict_beats_context() {
        // S25: two artifacts for a definition outside the run.
        let (mut f, d) = ctx_tag();
        ctx_use(&mut f, d, 10, "reg/app:", "reg/app:1");
        ctx_use(&mut f, d, 20, "reg/worker:", "reg/worker:1");
        let texts = outcome_texts(&f);
        assert_eq!(texts.len(), 2);
        assert!(texts[0].starts_with("$TAG is used for different artifacts"));
        assert_eq!(
            texts[1],
            "$TAG is defined in ctx.yml, which is not in this run's files"
        );
    }

    #[test]
    fn context_text() {
        // S12: a use of a definition outside the run.
        let (mut f, d) = ctx_tag();
        ctx_use(&mut f, d, 10, "reg/app:", "reg/app:1");
        assert_eq!(
            outcome_texts(&f),
            vec!["$TAG is defined in ctx.yml, which is not in this run's files"]
        );
    }

    /// Every group's outcomes with their resolve-anyway cases, by text.
    fn cases_of(f: &Fx) -> Vec<(Skip, Option<AnywayCase>)> {
        let (s, r) = (scene(f), Reach::new(&f.p));
        let gs = groups(&f.p, &f.seen);
        let all = gs.iter().flat_map(|g| check_cases(&s, &r, g));
        let mut out: Vec<_> = all.map(|(o, c)| (o.skip().clone(), c)).collect();
        out.sort_by(|a, b| a.0.text.cmp(&b.0.text));
        out
    }

    /// D503 (V §6.8 row 45b): a definition in a followed file, and a use
    /// site there: class `outside`, read only; the definition's row is case D
    /// (D491), the use-site group's none.
    #[test]
    fn followed_definition_row_45b() {
        let mut f = Fx::default();
        let d = f.def("TAG", EXT, 5);
        let tag = var(d, vec![lit(EXT, 5, 0, "1.0")]);
        f.use_(0, 10, 4, vec![lit(0, 10, 4, "reg/app:"), tag]);
        f.use_(EXT, 20, 4, vec![lit(EXT, 20, 4, "reg/x:1")]);
        let outside = |t: String, c| (Skip::new(ReasonClass::Outside, t), c);
        let d = Some(AnywayCase::FollowedDefinition);
        assert_eq!(
            cases_of(&f),
            vec![
                outside(
                    format!("$TAG is defined in {LABEL}, an external include (read only)"),
                    d
                ),
                outside(
                    format!("the reference is in {LABEL}, an external include (read only)"),
                    None
                ),
            ]
        );
    }

    /// D503, D491: case C (`outside-run-match`) never takes a followed
    /// definition: its outcome is case D, not `OutsideRun`.
    #[test]
    fn followed_definition_not_case_c_tag() {
        let mut f = Fx::default();
        let d = f.def("TAG", EXT, 5);
        f.use_(0, 10, 4, vec![var(d, vec![lit(EXT, 5, 0, "1.0")])]);
        let cases = cases_of(&f);
        assert_eq!(cases.len(), 1);
        assert!(
            cases
                .iter()
                .all(|(_, c)| *c != Some(AnywayCase::OutsideRun)),
            "{cases:?}"
        );
    }

    /// D491 (row 79): the context outcome of a definition in a followed file
    /// is case D; its row text (row 45b) is unchanged, and a definition in
    /// a context file stays case C.
    #[test]
    fn case_d_tags_followed_context() {
        let mut f = Fx::default();
        let d = f.def("TAG", EXT, 5);
        f.use_(0, 10, 4, vec![var(d, vec![lit(EXT, 5, 0, "1.0")])]);
        assert_eq!(
            tags(&f),
            vec![("context", Some(AnywayCase::FollowedDefinition))]
        );
        assert_eq!(
            outcome_texts(&f),
            vec![format!(
                "$TAG is defined in {LABEL}, an external include (read only)"
            )]
        );
        let (mut g, d) = ctx_tag();
        ctx_use(&mut g, d, 10, "reg/app:", "reg/app:1");
        assert_eq!(tags(&g), vec![("context", Some(AnywayCase::OutsideRun))]);
    }

    fn unseen_reason() -> Skip {
        Skip::new(ReasonClass::Follow, "include x is not read")
    }

    /// D490 (V §5.4 step 4): E is one more outcome of a group with a
    /// definition and a lent use, after every other outcome (VD38 order),
    /// carrying the use's VD5 reason.
    #[test]
    fn case_e_is_last_outcome() {
        let (mut f, d) = ctx_tag();
        let a = ctx_use(&mut f, d, 10, "reg/app:", "reg/app:1");
        ctx_use(&mut f, d, 20, "reg/worker:", "reg/worker:1");
        f.seen[a].unseen = Some(unseen_reason());
        let e = Some(AnywayCase::UnseenInclude);
        let got = tags(&f);
        assert_eq!(got.last(), Some(&("unseen", e)), "{got:?}");
        assert_eq!(got.iter().filter(|t| t.0 == "unseen").count(), 1);
        assert_eq!(
            got.iter().map(|t| t.0).collect::<Vec<_>>(),
            ["conflict", "context", "unseen"]
        );
        let (s, r) = (scene(&f), Reach::new(&f.p));
        let out = check(&s, &r, &groups(&f.p, &f.seen)[0]);
        assert_eq!(out.last().map(Outcome::skip), Some(&unseen_reason()));
    }

    /// D490, D492: a group without a definition (a tail literal at the use
    /// site) gets no E outcome; nor does a group whose uses are not lent.
    #[test]
    fn case_e_none_without_definition() {
        let mut f = Fx::default();
        let a = f.use_(0, 10, 4, vec![lit(0, 10, 4, "reg/app:1.0")]);
        f.seen[a].unseen = Some(unseen_reason());
        assert_eq!(tags(&f), vec![]);
        let (mut g, d) = tag_fx();
        tag_use(&mut g, d, 10, "app:");
        assert_eq!(tags(&g), vec![]);
    }

    /// Guard (row 45): a definition in a context file keeps BA's text and
    /// its case C tag.
    #[test]
    fn context_file_keeps_row_45() {
        let (mut f, d) = ctx_tag();
        ctx_use(&mut f, d, 10, "reg/app:", "reg/app:1");
        let text = "$TAG is defined in ctx.yml, which is not in this run's files";
        assert_eq!(
            cases_of(&f),
            vec![(
                Skip::new(ReasonClass::Outside, text),
                Some(AnywayCase::OutsideRun)
            )]
        );
    }

    /// L2 (T37): a use-site group in a context file gets the context skip.
    #[test]
    fn context_use_site_group() {
        let mut f = Fx::default();
        f.use_(2, 10, 4, vec![lit(2, 10, 4, "reg/app:1")]);
        assert_eq!(
            outcome_texts(&f),
            vec!["the reference is in ctx.yml, which is not in this run's files"]
        );
    }

    /// M4 (T43): a name is cut at `NAME_MAX` chars, on a char boundary.
    #[test]
    fn long_names_clipped() {
        assert_eq!(clip("abc", 3), "abc");
        assert_eq!(clip("abcd", 3), "abc…");
        assert_eq!(clip("äöüß", 2), "äö…");
        let mut f = Fx::default();
        let d = f.def(&"N".repeat(100), 2, 5);
        f.use_(0, 10, 4, vec![var(d, vec![lit(2, 5, 0, "1.0")])]);
        let name = "N".repeat(NAME_MAX);
        assert_eq!(
            outcome_texts(&f),
            vec![format!(
                "${name}… is defined in ctx.yml, which is not in this run's files"
            )]
        );
    }

    #[test]
    fn styles_differ() {
        let (mut f, d) = tag_fx();
        // One artifact (no rule 1 conflict), two styles.
        let a = tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 20, "app:");
        f.seen[a].style = Some("digest".to_string());
        f.seen[b].style = Some("tag".to_string());
        assert_eq!(
            outcome_texts(&f),
            vec![
                "$TAG is pinned in different styles by its uses: digest (.gitlab-ci.yml:11), tag (.gitlab-ci.yml:21)"
            ]
        );
    }

    type Tags = Vec<(&'static str, Option<AnywayCase>)>;

    /// Case E (D490): `Outcome::Unseen` carries its use's VD5 reason.
    #[test]
    fn outcome_unseen_skip() {
        let skip = Skip::new(ReasonClass::Follow, "include x is not read");
        assert_eq!(Outcome::Unseen(skip.clone()).skip(), &skip);
        assert_eq!(Seen::default().unseen, None);
    }

    /// The outcome kinds of every group with their cases, in group order.
    fn tags(f: &Fx) -> Tags {
        let scene = scene(f);
        let r = Reach::new(&f.p);
        let kind = |o: &Outcome| match o {
            Outcome::Off(_) => "off",
            Outcome::Conflict(_) => "conflict",
            Outcome::Context(_) => "context",
            Outcome::Marked(_) => "marked",
            Outcome::Unresolvable(_) => "unresolvable",
            Outcome::AlsoUsed(_) => "also-used",
            Outcome::Styles(_) => "styles",
            Outcome::Unseen(_) => "unseen",
        };
        groups(&f.p, &f.seen)
            .iter()
            .flat_map(|g| check_cases(&scene, &r, g))
            .map(|(o, c)| (kind(&o), c))
            .collect()
    }

    /// One fixture per row of D413's tagging list: its name, the project
    /// and the expected `(outcome, case)` list.
    fn tagging_fixtures() -> Vec<(&'static str, Fx, Tags)> {
        use AnywayCase::{DifferentArtifacts as A, OtherReaders as B, OutsideRun as C};
        let mut out: Vec<(&'static str, Fx, Tags)> = Vec::new();
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "reg/app:");
        let b = tag_use(&mut f, d, 20, "reg/worker:");
        f.seen[a].artifact = Some("reg/app:1.0".to_string());
        f.seen[b].artifact = Some("reg/worker:1.0".to_string());
        out.push(("rule 1", f, vec![("conflict", Some(A))]));
        let (mut f, d) = tag_fx();
        let a = tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 20, "app:");
        f.seen[a].style = Some("digest".to_string());
        f.seen[b].style = Some("tag".to_string());
        out.push(("styles", f, vec![("styles", Some(A))]));
        let (mut f, d) = ctx_tag();
        ctx_use(&mut f, d, 10, "reg/app:", "reg/app:1");
        out.push(("context, defined", f, vec![("context", Some(C))]));
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "reg/app:");
        f.failed(0, 20, 4, &[d]);
        out.push(("rule 2b", f, vec![("unresolvable", Some(B))]));
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        occ(&mut f, d, 0, 3, "pushed by script:");
        out.push(("rule 2", f, vec![("also-used", Some(B))]));
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        let b = tag_use(&mut f, d, 20, "lib:");
        f.seen[b].off = Some(OFF.to_string());
        out.push(("rule 2, off use", f, vec![("also-used", Some(B))]));
        let (mut f, d) = tag_fx();
        tag_use(&mut f, d, 10, "app:");
        f.p.occurrences.push(Occurrence {
            def: DefId(d),
            at: site(0, 3, 4),
            what: "forwarded to downstream project g/down".to_string(),
            opaque: true,
        });
        out.push(("rule 2, downstream", f, vec![("also-used", Some(B))]));
        let mut f = Fx::default();
        job_use(&mut f, "ra", "job a");
        job_use(&mut f, "rb", "job b");
        out.push(("rule 4", f, vec![("conflict", None)]));
        let (mut f, d) = tag_fx();
        for line in [10, 20] {
            let i = tag_use(&mut f, d, line, "app:");
            f.seen[i].off = Some(OFF.to_string());
        }
        out.push(("all off", f, vec![("off", None)]));
        let (mut f, d) = tag_fx();
        let frozen = Skip::new(ReasonClass::Frozen, "frozen");
        f.p.defs[d as usize].frozen = Some(frozen);
        tag_use(&mut f, d, 10, "app:");
        out.push(("mark", f, vec![("marked", None)]));
        let mut f = Fx::default();
        job_use(&mut f, "r1", "job a");
        f.failed(0, 30, 4, &[]);
        out.push(("site failed", f, vec![("unresolvable", None)]));
        let mut f = Fx::default();
        job_use(&mut f, "r1", "job a");
        let b = job_use(&mut f, "r1", "job b");
        f.seen[b].dropped = Some("ignored".to_string());
        out.push(("site other", f, vec![("also-used", None)]));
        let mut f = Fx::default();
        f.use_(2, 10, 4, vec![lit(2, 10, 4, "reg/app:1")]);
        out.push(("context, no definition", f, vec![("context", None)]));
        out
    }

    /// D413 (V §5.9 table): rule 1 and styles are case A, rules 2 and 2b
    /// case B, a definition outside the run case C; rule 4, all-off, a mark,
    /// D378's site checks and a use site outside the run are no case.
    #[test]
    fn check_cases_tags_rules() {
        for (name, f, want) in tagging_fixtures() {
            assert_eq!(tags(&f), want, "{name}");
        }
    }

    /// Guard (D413): `check` is the projection of `check_cases` (also
    /// asserted by `outcome_texts` for every fixture above).
    #[test]
    fn check_is_projection_of_check_cases() {
        for (name, f, _) in tagging_fixtures() {
            let texts = outcome_texts(&f);
            assert_eq!(texts.len(), tags(&f).len(), "{name}");
        }
    }

    #[test]
    fn prop_groups_partition() {
        // Every non-dropped `Ok` use is in exactly one group; group sites are distinct.
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..300 {
            let mut f = Fx::default();
            let mut defs: Vec<(u32, u32, usize)> = Vec::new();
            for k in 0..1 + next(4) as usize {
                let file = next(3) as u32;
                let line = 5 + k;
                defs.push((f.def(&format!("D{k}"), file, line), file, line));
            }
            for n in 0..next(12) as usize {
                let (file, line) = (next(3) as u32, 10 + n);
                let mut parts = Vec::new();
                for j in 0..1 + next(2) as usize {
                    let at_col = 1 + j;
                    parts.push(match next(3) {
                        0 => lit(file, line, at_col, "x"),
                        1 => {
                            let (d, dfile, dline) = defs[next(defs.len() as u64) as usize];
                            var(d, vec![lit(dfile, dline, 0, "v")])
                        }
                        _ => Part::Computed {
                            name: "CI_X".to_string(),
                            value: "c".to_string(),
                        },
                    });
                }
                if next(5) == 0 {
                    let d = defs[0].0;
                    f.failed(file, line, 0, &[d]);
                } else {
                    f.push(file, line, 0, Ok(Composed { parts }));
                }
                if next(5) == 0 {
                    let last = f.seen.len() - 1;
                    f.seen[last].dropped = Some("ignored".to_string());
                }
            }
            let expected: Vec<usize> = (0..f.p.uses.len())
                .filter(|&i| f.p.uses[i].value.is_ok() && f.seen[i].dropped.is_none())
                .collect();
            let gs = groups(&f.p, &f.seen);
            let mut members: Vec<usize> = gs.iter().flat_map(|g| g.uses.clone()).collect();
            members.sort_unstable();
            assert_eq!(members, expected);
            let sites: BTreeSet<(FileId, usize)> = gs
                .iter()
                .map(|g| (g.site.file, g.site.span.start))
                .collect();
            assert_eq!(sites.len(), gs.len());
            outcome_texts(&f);
        }
    }
}
