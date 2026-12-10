//! Steps 9–10 of the pass (V §5.4, §8; D401–D403): one row per group at
//! its edit site, skipped and failed rows per use site, orphans, and the
//! order of a file's rows. Lane W.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::edit::{self, Splice};
use crate::files::ProjectFile;
use crate::origin::{DefId, FileId, Project, Site};
use crate::plugin::{Finding, ProjectFiles};
use crate::policy::anyway::AnywayCase;
use crate::report::{Notice, ReasonClass, Skip, Status, UseAt, VarKeys};
use crate::share::{NAME_MAX, Outcome, TEXT_MAX, clip};
use crate::text::LineIndex;

use super::stale::Kept;
use super::{GroupPlan, Merged, PassOut, Planned, Routed, UseState, exceeded_reason, guard};

/// The file table as the rows read it: displays, token texts and columns
/// (each file's line index built once, so a column costs no scan).
struct Table<'a> {
    files: &'a dyn ProjectFiles,
    lines: BTreeMap<FileId, LineIndex>,
}

impl<'a> Table<'a> {
    fn new(files: &'a dyn ProjectFiles) -> Self {
        Self {
            files,
            lines: BTreeMap::new(),
        }
    }

    fn file(&self, id: FileId) -> Option<&'a ProjectFile> {
        self.files.file(id)
    }

    /// Rows sit in run files only (V §5.4 step 9).
    fn in_run(&self, id: FileId) -> bool {
        self.file(id).is_some_and(|f| f.in_run)
    }

    fn display(&self, id: FileId) -> String {
        self.file(id).map(|f| f.display.clone()).unwrap_or_default()
    }

    fn text(&self, id: FileId) -> &'a str {
        let text = self.file(id).and_then(|f| f.text.as_deref().ok());
        text.unwrap_or_default()
    }

    /// The token of `at` as written: the bytes inside its quotes when they
    /// are the value, else the whole token.
    fn token(&self, at: &Site) -> &'a str {
        let range = at.verbatim.clone().unwrap_or_else(|| at.span.clone());
        self.text(at.file).get(range).unwrap_or_default()
    }

    /// 0-based byte column of `at` in its line.
    fn col(&mut self, at: &Site) -> usize {
        let text = self.text(at.file);
        let lines = (self.lines.entry(at.file)).or_insert_with(|| LineIndex::new(text));
        at.span.start - lines.line_start(at.line).unwrap_or(0).min(at.span.start)
    }
}

/// A finding with no outcome yet: the row's static part.
fn base(kind: &'static str, line: usize, reference: &str, old: &str) -> Finding {
    Finding {
        line,
        kind,
        reference: reference.to_string(),
        old: old.to_string(),
        new: None,
        status: Status::Ok,
        reason: None,
        reason_class: None,
        edits: Vec::new(),
        follow_up: None,
        notice: Notice::Plain,
    }
}

/// `Status` of a plan that is a problem (skipped or unresolved), by what
/// it is not: the writes of those statuses stay in the constructors (D238).
fn is_problem(status: Status) -> bool {
    !matches!(status, Status::Ok | Status::Pinned | Status::Updated)
}

/// What became of one group, as the row says it.
enum Fate<'a> {
    /// Resolved and routed: the plan, and the refusal that overrides it.
    Routed(&'a Routed),
    /// Not resolved: the sharing outcome or parse error that stopped it.
    Stopped(&'a Skip, bool),
}

/// The fate of group `gp`, if it has one (a group neither stopped nor
/// routed has no row yet).
fn fate<'a>(gp: &'a GroupPlan, routed: Option<&'a Routed>) -> Option<Fate<'a>> {
    if let Some(r) = routed {
        return Some(Fate::Routed(r));
    }
    let why = gp.row.as_ref()?;
    // VD38: a conflict is the first outcome, and `unresolved` (V §5.6),
    // unless the row is a later outcome's (S58, VD64; D612). A row that is
    // none of the outcomes (N3's site text, D495) keeps the status.
    let first = matches!(gp.outcomes.first(), Some(Outcome::Conflict(_)));
    let conflict = first && !gp.outcomes.iter().skip(1).any(|o| o.skip() == why);
    Some(Fate::Stopped(why, conflict))
}

/// The edit-site token of a pinned or updated group after its value
/// splices (those in `routed`, told from the comment's by their text).
fn token_after(table: &Table<'_>, site: &Site, r: &Routed) -> Option<String> {
    let verbatim = site.verbatim.as_ref()?;
    let value = |s: &Splice| r.plan.edits.iter().any(|e| e.with == s.text);
    let own = r
        .splices
        .iter()
        .filter(|(f, s)| *f == site.file && value(s));
    let inside = own.filter(|(_, s)| s.start >= verbatim.start && s.end <= verbatim.end);
    let rebased: Vec<Splice> = inside
        .map(|(_, s)| Splice::replace(s.start - verbatim.start, s.end - verbatim.start, &s.text))
        .collect();
    Some(edit::apply(table.token(site), &rebased))
}

fn def_name<T>(project: &Project<T>, id: DefId) -> Option<&str> {
    let direct = project.defs.get(id.0 as usize).filter(|d| d.id == id);
    let found = direct.or_else(|| project.defs.iter().find(|d| d.id == id));
    found.map(|d| d.name.as_str())
}

/// Step 9a (D401, V §8; §F.13): the row of group `gp` and the run file it
/// sits in: at its edit site when that is a run file, else at its first
/// use site in a run file (by file, line, column), else none. `old`/`new`
/// are the token there before and after, the reference the composed text of
/// the first use; `variable` only at a definition's edit site, `uses` the
/// use sites (sorted, deduped) when one differs from the row's.
fn group<T>(
    project: &Project<T>,
    gp: &GroupPlan,
    routed: Option<&Routed>,
    table: &mut Table<'_>,
) -> Option<(FileId, Planned)> {
    if gp.dissolved {
        return None; // its uses belong to its site groups (§F.2)
    }
    let fate = fate(gp, routed)?;
    let g = &gp.group;
    // D494: a restored lent use (`Err`) keeps its VD5 row at its own site;
    // the group's row sits at a member that was not restored.
    let live = |&&i: &&usize| project.uses[i].value.is_ok();
    let all_restored = !g.uses.iter().any(|&i| project.uses[i].value.is_ok());
    let unseen = |o: &Outcome| matches!(o, Outcome::Unseen(s) if Some(s) == gp.row.as_ref());
    if all_restored && (g.def.is_none() || gp.outcomes.iter().any(unseen)) {
        return None; // D613: the uses' own rows stand
    }
    let first = &project.uses[*g.uses.iter().find(live).or(g.uses.first())?];
    let at_site = table.in_run(g.site.file);
    let site = if at_site {
        &g.site
    } else {
        let run = |&&i: &&usize| table.in_run(project.uses[i].at.file);
        let members = g.uses.iter().filter(live);
        let found = members.clone().find(run);
        &project.uses[*found.or_else(|| g.uses.iter().find(run))?].at
    };
    // D502: a group not looked up shows followed text as written.
    let looked_up = matches!(fate, Fate::Routed(_));
    let composed = || match all_restored {
        true => table.token(site).to_string(),
        false => first.value.as_ref().map(|c| c.text()).unwrap_or_default(),
    };
    let reference = guard::shown(first, table.files, looked_up).or_text(composed);
    let old = table.token(site);
    let mut f = base(first.kind, site.line, &reference, old);
    match fate {
        Fate::Stopped(why, conflict) if conflict => f = f.unresolved(why.clone()),
        Fate::Stopped(why, _) => f = f.skipped(why.clone()),
        Fate::Routed(r) => {
            let own: Vec<Splice> = (r.splices.iter())
                .filter(|(file, _)| *file == site.file)
                .map(|(_, s)| s.clone())
                .collect();
            // Every splice of a group is in its edit site's file (the value
            // and the comment are one scalar's); a group that is not would
            // be written in part: internal error, nothing written.
            let split = own.len() != r.splices.len();
            debug_assert!(!split, "splices outside the row's file: {r:?}");
            let plan = &r.plan;
            if split {
                f = f.unresolved(Skip::new(ReasonClass::Error, SPLIT));
            } else if let Some(why) = &r.row {
                // Refused in routing, merge or the post-check: a problem
                // status of the plan stays, anything else is a skip.
                f = f.skipped(why.clone());
                if is_problem(plan.status) {
                    f.status = plan.status;
                }
            } else {
                f.status = plan.status;
                let problem = is_problem(plan.status);
                f.reason = plan.reason.as_ref().map(|s| s.text.clone());
                f.reason_class = plan.reason.as_ref().filter(|_| problem).map(|s| s.class);
                f.notice = plan.notice;
                if matches!(plan.status, Status::Pinned | Status::Updated) {
                    f.new = token_after(table, site, r);
                    f.edits = own;
                }
            }
        }
    }
    let var = if gp.anyway.is_empty() && !gp.unseen {
        var_keys(project, gp, site, table)
    } else {
        site_keys(gp, f.status)
    };
    let col = table.col(site);
    Some((
        site.file,
        Planned {
            finding: f,
            var,
            col,
        },
    ))
}

/// The reason of a group whose splices are not all in one file.
const SPLIT: &str = "internal: edit outside the row's file";

/// The keys of a site group's row (V §5.9, D421, §L L5): only a pinned or
/// ok row resolved anyway; a refused one is a plain use-site row.
fn site_keys(gp: &GroupPlan, status: Status) -> Option<VarKeys> {
    if !matches!(status, Status::Pinned | Status::Ok) {
        return None;
    }
    // D492: an ordinary use-site group maintained under case E (`unseen`,
    // set by settle) has no `anyway`; it is routed as an ordinary group.
    let mut cases = gp.anyway.clone();
    if gp.unseen {
        cases.push(AnywayCase::UnseenInclude);
    }
    cases.sort();
    cases.dedup();
    // T18e: names are repository text, cut like a variable name.
    let mut names: Vec<String> = gp.names.iter().map(|n| clip(n, NAME_MAX)).collect();
    names.sort();
    names.dedup();
    Some(VarKeys {
        variable: None,
        uses: Vec::new(),
        resolved_anyway: cases.into_iter().map(|c| c.key()).collect(),
        names,
    })
}

/// The row's `variable` and `uses` (V §8, D356).
fn var_keys<T>(
    project: &Project<T>,
    gp: &GroupPlan,
    site: &Site,
    table: &Table<'_>,
) -> Option<VarKeys> {
    let g = &gp.group;
    let variable = g
        .def
        .filter(|_| std::ptr::eq(site, &g.site))
        .and_then(|d| def_name(project, d))
        .map(|name| clip(name, NAME_MAX));
    let mut uses: Vec<UseAt> = g
        .uses
        .iter()
        .map(|&i| &project.uses[i].at)
        .inspect(|_| {
            #[cfg(test)]
            super::steps::tick();
        })
        .map(|at| UseAt::new(table.display(at.file), at.line + 1, at.file))
        .collect();
    uses.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    uses.dedup();
    let here = UseAt::new(table.display(site.file), site.line + 1, site.file);
    if uses.iter().all(|u| *u == here) {
        uses.clear();
    }
    (variable.is_some() || !uses.is_empty()).then_some(VarKeys {
        variable,
        uses,
        resolved_anyway: Vec::new(),
        names: Vec::new(),
    })
}

/// The one row builder of skipped and failed uses (§F.13, D401): one
/// `skipped` row per distinct (use site, reason) for each `(use index,
/// reason)`, at the use site, in run files only (no dedup by site alone:
/// two reasons at one site are two rows). Reasons are clipped (M4). A use
/// in `stale` (D438) keeps that held digest although its tag moved: its
/// row is `unresolved (stale pin <12> kept: <reason>)` instead, or its
/// plan's own `unresolved` row (D440).
fn skips<T>(
    project: &Project<T>,
    table: &mut Table<'_>,
    uses: Vec<(usize, Skip)>,
    stale: &BTreeMap<usize, Kept>,
) -> BTreeMap<FileId, Vec<Planned>> {
    let mut seen: BTreeSet<(FileId, usize, Cow<'static, str>)> = BTreeSet::new();
    let mut out: BTreeMap<FileId, Vec<Planned>> = BTreeMap::new();
    for (i, why) in uses {
        let u = &project.uses[i];
        let why = match why.text.chars().nth(TEXT_MAX) {
            Some(_) => Skip::new(why.class, clip(&why.text, TEXT_MAX)),
            None => why, // a fixed text stays shared (T26 N4)
        };
        let key = (u.at.file, u.at.span.start, why.text.clone());
        if !table.in_run(u.at.file) || !seen.insert(key) {
            continue;
        }
        let written = table.token(&u.at);
        let finding = base(u.kind, u.at.line, written, written);
        let finding = match stale.get(&i) {
            Some(kept) => finding.unresolved(super::stale::kept_row(kept, &why.text)),
            None => finding.skipped(why),
        };
        let col = table.col(&u.at);
        let var = None;
        out.entry(u.at.file)
            .or_default()
            .push(Planned { finding, var, col });
    }
    out
}

/// Every `Err` use `keep` accepts with its reason: the plugin's own, or the
/// cause of the limit when the model exceeded one (B.T5b: with `exceeded`
/// set every `Err` use is the budget's; pin-core cannot tell the plugin's
/// text, which names no cause).
fn failed_uses<T>(project: &Project<T>, keep: &dyn Fn(usize) -> bool) -> Vec<(usize, Skip)> {
    let failed = project.uses.iter().enumerate().filter_map(|(i, u)| {
        #[cfg(test)]
        super::steps::tick();
        let f = u.value.as_ref().err().filter(|_| keep(i))?;
        let text = match project.exceeded {
            Some(c) => exceeded_reason(c).into(),
            None => f.reason.text.clone(),
        };
        Some((i, Skip::new(f.reason.class, text)))
    });
    failed.collect()
}

/// Step 10 (D403, VD61; §F.13): the definitions in orphan-root files whose
/// group was pinned or updated (it has splices and no refusal), as
/// (display, 1-based line), sorted: the end-of-run note names them (S51).
fn orphans<T>(
    project: &Project<T>,
    groups: &[GroupPlan],
    routed: &[Routed],
    files: &dyn ProjectFiles,
) -> Vec<(String, usize)> {
    if project.orphans.is_empty() {
        return Vec::new();
    }
    let written = routed.iter().filter(|r| {
        let changed = matches!(r.plan.status, Status::Pinned | Status::Updated);
        changed && r.row.is_none() && !r.splices.is_empty()
    });
    let sites: BTreeSet<(FileId, usize)> = written
        .filter_map(|r| groups.get(r.group))
        .map(|g| (g.group.site.file, g.group.site.span.start))
        .collect();
    let listed = project.defs.iter().filter(|d| {
        project.orphans.contains(&d.at.file) && sites.contains(&(d.at.file, d.at.span.start))
    });
    let display = |d: &crate::origin::Definition| {
        let name = files.file(d.at.file).map(|f| f.display.clone());
        (name.unwrap_or_default(), d.at.line + 1)
    };
    let mut out: Vec<(String, usize)> = listed.map(display).collect();
    out.sort();
    out.dedup();
    out
}

/// A file's rows by (line, column), stably (D401; §F.13): flow style puts
/// several rows on one line.
fn order(rows: &mut [Planned]) {
    rows.sort_by_key(|p| (p.finding.line, p.col));
}

/// Steps 9–10 (D401–D403; §F.13): the rows of every run file (per-file,
/// group and failed rows) and the orphans. A file that does not scan keeps
/// its error: its rows are not added. `stale`: the failed uses keeping a
/// stale pin (D438), by use index.
pub(crate) fn assemble<T>(
    project: &Project<T>,
    states: &[UseState],
    groups: &[GroupPlan],
    m: Merged,
    files: &dyn ProjectFiles,
    stale: &BTreeMap<usize, Kept>,
) -> PassOut {
    let mut table = Table::new(files);
    let Merged {
        routed,
        mut per_file,
    } = m;
    let by_group: BTreeMap<usize, &Routed> = routed.iter().map(|r| (r.group, r)).collect();
    let mut added: BTreeMap<FileId, Vec<Planned>> = BTreeMap::new();
    for (gi, gp) in groups.iter().enumerate() {
        #[cfg(test)]
        super::steps::tick();
        let row = group(project, gp, by_group.get(&gi).copied(), &mut table);
        if let Some((id, row)) = row {
            added.entry(id).or_default().push(row);
        }
    }
    // A dropped use (pinning off, ignored) has no row, as per file.
    let kept = |i: usize| states.get(i).is_none_or(|s| s.seen.dropped.is_none());
    for (id, rows) in skips(project, &mut table, failed_uses(project, &kept), stale) {
        added.entry(id).or_default().extend(rows);
    }
    for (id, rows) in added {
        if let Ok(have) = per_file.entry(id).or_insert_with(|| Ok(Vec::new())) {
            have.extend(rows);
        }
    }
    per_file.values_mut().flatten().for_each(|rows| order(rows));
    let orphans = orphans(project, groups, &routed, files);
    PassOut {
        files: per_file,
        orphans,
        notes: Vec::new(),
        context: Vec::new(),
    }
}

/// One `skipped` row per distinct (use site, reason) for every `Err` use in
/// a run file (delta review H1; `exceeded_reason(c)` when the model
/// exceeded, B.T5b), by file. The driver reaches these rows through
/// [`assemble`]; this wrapper serves the tests.
#[cfg(test)]
pub(crate) fn failed<T>(
    project: &Project<T>,
    files: &dyn ProjectFiles,
) -> BTreeMap<FileId, Vec<Planned>> {
    let mut table = Table::new(files);
    skips(
        project,
        &mut table,
        failed_uses(project, &|_| true),
        &BTreeMap::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Splice;
    use crate::files::MemFiles;
    use crate::origin::{Class, Exceeded, Part, Plan};
    use crate::report::{ReasonClass, Skip, Status, UseAt, VarKeys};
    use crate::run::pass::fake::{FAKE_OVER, FakeTarget, Model, exceeded, var};
    use crate::share::{NAME_MAX, Outcome, Seen, TEXT_MAX, groups};

    const DIGEST: &str = "@sha256:abc";

    /// The groups of `p` as the driver plans them: first use represents,
    /// nothing refused.
    fn plans(p: &Project<FakeTarget>) -> Vec<GroupPlan> {
        let seen = vec![Seen::default(); p.uses.len()];
        let gs = groups(p, &seen);
        let plan = |g: crate::share::Group| GroupPlan {
            rep: g.uses.first().copied(),
            ..GroupPlan::new(g)
        };
        gs.into_iter().map(plan).collect()
    }

    /// A pinned group: its value edit appends `DIGEST` at the end of the
    /// edit-site token (`end` = that byte offset).
    fn pinned(group: usize, file: FileId, end: usize) -> Routed {
        let edit = crate::origin::TextEdit {
            range: 0..0,
            with: DIGEST.to_string(),
        };
        Routed {
            group,
            plan: Plan {
                edits: vec![edit],
                ..Plan::new(Status::Pinned)
            },
            splices: vec![(file, Splice::insert(end, DIGEST))],
            row: None,
        }
    }

    fn at(file: &str, line: usize) -> UseAt {
        UseAt {
            file: file.to_string(),
            line,
            external: false,
        }
    }

    const GO: &str =
        "variables:\n  GO_IMAGE: golang:1.22\na:\n  image: $GO_IMAGE\nb:\n  image: $GO_IMAGE\n";

    /// S1: `GO_IMAGE` defined once, used by two jobs.
    fn s1(files: &MemFiles) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let def_at = m.site("ci.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        for (n, job) in ["a", "b"].into_iter().enumerate() {
            let use_at = m.site_nth("ci.yml", "$GO_IMAGE", n);
            m.use_ok("image", use_at, job, vec![var(d, vec![lit.clone()])]);
        }
        m.build()
    }

    /// V §8: a group row sits at the definition (the edit site), carries
    /// `variable` and every use site, `old`/`new` are the edit-site token
    /// before and after, the reference is the composed text.
    #[test]
    fn group_row_at_definition() {
        let files = MemFiles::new().run("ci.yml", GO);
        let p = s1(&files);
        let gp = plans(&p);
        let end = GO.find("golang:1.22").unwrap() + "golang:1.22".len();
        let routed = pinned(0, FileId(0), end);
        let mut t = Table::new(&files);
        let (file, row) = group(&p, &gp[0], Some(&routed), &mut t).expect("a row");
        assert_eq!(file, FileId(0));
        let f = &row.finding;
        assert_eq!((f.line, f.kind, f.status), (1, "image", Status::Pinned));
        assert_eq!(f.reference, "golang:1.22");
        assert_eq!(f.old, "golang:1.22");
        assert_eq!(f.new.as_deref(), Some("golang:1.22@sha256:abc"));
        assert_eq!(f.edits, vec![Splice::insert(end, DIGEST)]);
        assert_eq!(row.col, "  GO_IMAGE: ".len());
        let keys = VarKeys {
            variable: Some("GO_IMAGE".to_string()),
            uses: vec![at("ci.yml", 4), at("ci.yml", 6)],
            resolved_anyway: Vec::new(),
            names: Vec::new(),
        };
        assert_eq!(row.var, Some(keys));
    }

    /// A use-site literal read by two jobs: one site, so no `uses`; no
    /// `variable` either (it is not a definition).
    #[test]
    fn uses_absent_when_all_at_site() {
        let text = ".tpl:\n  image: reg.example.com/app:1.2\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "reg.example.com/app:1.2");
        for job in ["a", "b"] {
            m.use_ok("image", at.clone(), job, vec![m.lit(&at)]);
        }
        let p = m.build();
        let gp = plans(&p);
        assert_eq!((gp.len(), gp[0].group.uses.len()), (1, 2));
        let end = text.find("reg.example.com/app:1.2").unwrap() + "reg.example.com/app:1.2".len();
        let routed = pinned(0, FileId(0), end);
        let mut t = Table::new(&files);
        let (_, row) = group(&p, &gp[0], Some(&routed), &mut t).expect("a row");
        assert_eq!(row.var, None);
        assert_eq!(row.finding.line, 1);
    }

    /// S10: `$REG/app:1.2` is edited at the use site: no `variable`; the
    /// token is as written, the digest follows it.
    #[test]
    fn use_site_row_has_no_variable() {
        let text = "variables:\n  REG: reg.example.com\na:\n  image: $REG/app:1.2\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "reg.example.com");
        let lit = m.lit(&def_at);
        let d = m.def("REG", def_at, "global");
        let at = m.site("ci.yml", "$REG/app:1.2");
        let tail = Part::Literal {
            at: at.clone(),
            range: 4..12,
            text: "/app:1.2".to_string(),
        };
        m.use_ok("image", at, "a", vec![var(d, vec![lit]), tail]);
        let p = m.build();
        let gp = plans(&p);
        assert_eq!(gp[0].group.class, Class::Literal);
        let end = text.find("$REG/app:1.2").unwrap() + "$REG/app:1.2".len();
        let routed = pinned(0, FileId(0), end);
        let (_, row) = group(&p, &gp[0], Some(&routed), &mut Table::new(&files)).unwrap();
        assert_eq!(row.var, None);
        let f = &row.finding;
        assert_eq!(f.reference, "reg.example.com/app:1.2");
        assert_eq!(f.old, "$REG/app:1.2");
        assert_eq!(f.new.as_deref(), Some("$REG/app:1.2@sha256:abc"));
        assert_eq!(f.line, 3);
    }

    /// S12/S25: the definition is in a context file: the row is at the
    /// first use site in the run (V §7), with the group's reason; the
    /// definition is not shown as a variable.
    #[test]
    fn context_edit_site_row_at_first_run_use() {
        let run = "x: 1\na:\n  image: $GO_IMAGE\nb:\n  image: $GO_IMAGE\n";
        let ctx = "variables:\n  GO_IMAGE: golang:1.22\n";
        let files = MemFiles::new().run("ci.yml", run).repo("ctx.yml", ctx);
        let mut m = Model::over(&files);
        let def_at = m.site("ctx.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        for (n, job) in ["a", "b"].into_iter().enumerate() {
            let use_at = m.site_nth("ci.yml", "$GO_IMAGE", n);
            m.use_ok("image", use_at, job, vec![var(d, vec![lit.clone()])]);
        }
        let p = m.build();
        let mut gp = plans(&p);
        let why = Skip::new(
            ReasonClass::Outside,
            "$GO_IMAGE is defined in ctx.yml, which is not in this run's files",
        );
        gp[0].outcomes = vec![Outcome::Context(why.clone())];
        gp[0].row = Some(why.clone());
        gp[0].rep = None;
        let (file, row) = group(&p, &gp[0], None, &mut Table::new(&files)).expect("a row");
        assert_eq!(file, FileId(0));
        let f = &row.finding;
        assert_eq!((f.line, f.status), (2, Status::Skipped));
        assert_eq!(f.reason.as_deref(), Some(&*why.text));
        assert_eq!(f.reason_class, Some(ReasonClass::Outside));
        assert_eq!((f.old.as_str(), f.new.as_deref()), ("$GO_IMAGE", None));
        assert!(f.edits.is_empty());
        assert_eq!(row.var.as_ref().and_then(|v| v.variable.clone()), None);
    }

    /// V §8: a group with no site in the run gives no row.
    #[test]
    fn no_run_site_no_row() {
        let ctx = "variables:\n  GO_IMAGE: golang:1.22\na:\n  image: $GO_IMAGE\n";
        let files = MemFiles::new().run("ci.yml", "x: 1\n").repo("ctx.yml", ctx);
        let mut m = Model::over(&files);
        let def_at = m.site("ctx.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        let use_at = m.site("ctx.yml", "$GO_IMAGE");
        m.use_ok("image", use_at, "a", vec![var(d, vec![lit])]);
        let p = m.build();
        let mut gp = plans(&p);
        gp[0].row = Some(Skip::new(ReasonClass::Outside, "outside"));
        gp[0].rep = None;
        assert!(group(&p, &gp[0], None, &mut Table::new(&files)).is_none());
    }

    /// V §5.6 rule 1, VD38: a conflict is the group's first outcome and its
    /// row is `unresolved`; any other outcome is `skipped`.
    #[test]
    fn conflict_row_is_unresolved_others_skipped() {
        let files = MemFiles::new().run("ci.yml", GO);
        let p = s1(&files);
        let mut gp = plans(&p);
        let why = Skip::new(
            ReasonClass::Shared,
            "$GO_IMAGE is used for different artifacts",
        );
        gp[0].outcomes = vec![Outcome::Conflict(why.clone())];
        gp[0].row = Some(why.clone());
        gp[0].rep = None;
        let mut t = Table::new(&files);
        let (_, row) = group(&p, &gp[0], None, &mut t).unwrap();
        assert_eq!(row.finding.status, Status::Unresolved);
        assert_eq!(row.finding.reason_class, Some(ReasonClass::Shared));
        gp[0].outcomes = vec![Outcome::AlsoUsed(why)];
        let (_, row) = group(&p, &gp[0], None, &mut t).unwrap();
        assert_eq!(row.finding.status, Status::Skipped);
        // The definition row still lists every use site.
        assert_eq!(row.var.unwrap().uses.len(), 2);
    }

    /// A routed group that was refused or blocked (its splices gone) keeps
    /// the plan's problem status and the refusal's text, with no edit and no
    /// new token; a refusal on a plan that looks fine is a skip.
    #[test]
    fn refused_routed_group_has_no_edit() {
        let files = MemFiles::new().run("ci.yml", GO);
        let p = s1(&files);
        let gp = plans(&p);
        let why = Skip::new(
            ReasonClass::Error,
            "internal: edit changes another reference",
        );
        let blocked = Routed {
            group: 0,
            plan: Plan::unresolved(why.clone()),
            splices: Vec::new(),
            row: Some(why.clone()),
        };
        let mut t = Table::new(&files);
        let (_, row) = group(&p, &gp[0], Some(&blocked), &mut t).unwrap();
        let f = &row.finding;
        assert_eq!(f.status, Status::Unresolved);
        assert_eq!(f.reason.as_deref(), Some(&*why.text));
        assert_eq!((f.new.as_deref(), f.edits.len()), (None, 0));
        let odd = Routed {
            plan: Plan::new(Status::Pinned),
            ..blocked
        };
        let (_, row) = group(&p, &gp[0], Some(&odd), &mut t).unwrap();
        assert_eq!(row.finding.status, Status::Skipped);
        assert_eq!(row.finding.new, None);
    }

    const NOT_DEFINED: &str =
        "$X is not defined in the CI files (a settings, group, instance or run-time variable)";

    fn undefined() -> Skip {
        Skip::new(ReasonClass::UnknownValue, NOT_DEFINED)
    }

    /// The rows of file `id` as (0-based line, reason).
    fn reasons(rows: &BTreeMap<FileId, Vec<Planned>>, id: FileId) -> Vec<(usize, String)> {
        let rows = rows.get(&id).map(Vec::as_slice).unwrap_or_default();
        let reason = |p: &Planned| p.finding.reason.as_deref().unwrap_or_default().to_string();
        rows.iter().map(|p| (p.finding.line, reason(p))).collect()
    }

    const TWO: &str = "a:\n  image: $X\nb:\n  image: $X\n";

    /// Two uses of `TWO` in file `rel` that fail with `a` and `b`, one at
    /// each site.
    fn two_failed(files: &MemFiles, rel: &str, a: Skip, b: Skip) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        for (n, (job, why)) in [("a", a), ("b", b)].into_iter().enumerate() {
            m.use_err("image", m.site_nth(rel, "$X", n), job, why, &[]);
        }
        m.build()
    }

    /// An undefined `$X` is claimed and in no group: its row is `skipped`
    /// with the use's own reason, at the use site, the token as written
    /// (H1); two failed uses with one reason at one site are one row.
    #[test]
    fn failed_use_row_at_use_site() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let p = two_failed(&files, "ci.yml", undefined(), undefined());
        let rows = failed(&p, &files);
        assert_eq!(rows.len(), 1);
        let want = [(1, NOT_DEFINED.to_string()), (3, NOT_DEFINED.to_string())];
        assert_eq!(reasons(&rows, FileId(0)), want);
        let first = &rows[&FileId(0)][0];
        let f = &first.finding;
        assert_eq!((f.status, f.kind), (Status::Skipped, "image"));
        assert_eq!(f.reason_class, Some(ReasonClass::UnknownValue));
        assert_eq!((f.reference.as_str(), f.old.as_str()), ("$X", "$X"));
        assert_eq!((f.new.as_deref(), f.edits.len()), (None, 0));
        assert_eq!((first.col, first.var.is_none()), ("  image: ".len(), true));
        let mut m = Model::over(&files);
        for job in ["a", "b"] {
            m.use_err("image", m.site("ci.yml", "$X"), job, undefined(), &[]);
        }
        let rows = failed(&m.build(), &files);
        assert_eq!(reasons(&rows, FileId(0)).len(), 1);
    }

    /// A use in a context file gets no row (V §5.4 step 9).
    #[test]
    fn failed_use_in_context_file_no_row() {
        let files = MemFiles::new().run("ci.yml", "x: 1\n").repo("ctx.yml", TWO);
        let p = two_failed(&files, "ctx.yml", undefined(), undefined());
        assert!(failed(&p, &files).is_empty());
    }

    /// One row per distinct (use site, reason): the same reason at two
    /// sites is two rows, two reasons at one site are two rows.
    #[test]
    fn skip_rows_per_use_site_and_reason() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let p = two_failed(&files, "ci.yml", undefined(), undefined());
        let other = Skip::new(ReasonClass::Policy, "other");
        let uses = vec![(0, undefined()), (1, undefined()), (1, other)];
        let rows = skips(&p, &mut Table::new(&files), uses, &BTreeMap::new());
        let want = [(1, NOT_DEFINED), (3, NOT_DEFINED), (3, "other")];
        let got = reasons(&rows, FileId(0));
        assert_eq!(got, want.map(|(l, r)| (l, r.to_string())));
    }

    /// D438: a failed use keeping a stale pin is `unresolved (stale pin
    /// <12> kept: <its reason>)`; the others stay `skipped`.
    #[test]
    fn stale_failed_use_is_unresolved() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let p = two_failed(&files, "ci.yml", undefined(), undefined());
        let stale = BTreeMap::from([(1, Kept::Held(format!("sha256:{}", "1".repeat(64))))]);
        let uses = vec![(0, undefined()), (1, undefined())];
        let rows = skips(&p, &mut Table::new(&files), uses, &stale);
        let got: Vec<_> = (rows[&FileId(0)].iter())
            .map(|r| {
                (
                    r.finding.status,
                    r.finding.reason.clone().unwrap().to_string(),
                )
            })
            .collect();
        let stale = format!("stale pin sha256:111111111111 kept: {NOT_DEFINED}");
        let want = [
            (Status::Skipped, NOT_DEFINED.to_string()),
            (Status::Unresolved, stale),
        ];
        assert_eq!(got, want);
    }

    /// Plan review L7, V §5.4 step 9: two contexts at one site with two
    /// different reasons are two rows (no dedup by site alone).
    #[test]
    fn same_site_two_contexts_two_rows() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "$X");
        let cycle = Skip::new(ReasonClass::UnknownValue, "variable cycle: $A -> $B -> $A");
        m.use_err("image", at.clone(), "a", undefined(), &[]);
        m.use_err("image", at, "b", cycle.clone(), &[]);
        let rows = failed(&m.build(), &files);
        let want = [(1, NOT_DEFINED.to_string()), (1, cycle.text.to_string())];
        assert_eq!(reasons(&rows, FileId(0)), want);
    }

    /// Guard: two contexts at one site with one reason are one row.
    #[test]
    fn same_site_same_reason_one_row() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "$X");
        for job in ["a", "b"] {
            m.use_err("image", at.clone(), job, undefined(), &[]);
        }
        let p = m.build();
        let rows = skips(
            &p,
            &mut Table::new(&files),
            vec![(0, undefined()), (1, undefined())],
            &BTreeMap::new(),
        );
        assert_eq!(reasons(&rows, FileId(0)).len(), 1);
    }

    /// M4 (T43): a long `Failed.reason` and a long definition name are cut
    /// (TEXT_MAX 200, NAME_MAX 64 chars) and end in `…`.
    #[test]
    fn long_names_clipped() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let long = Skip::new(ReasonClass::UnknownValue, "r".repeat(300));
        let p = two_failed(&files, "ci.yml", long, undefined());
        let rows = failed(&p, &files);
        let reason = rows[&FileId(0)][0].finding.reason.clone().unwrap();
        assert_eq!(reason.chars().count(), TEXT_MAX + 1);
        assert!(reason.ends_with('…'));
        let files = MemFiles::new().run("ci.yml", GO);
        let mut p = s1(&files);
        p.defs[0].name = "N".repeat(100);
        let gp = plans(&p);
        let routed = pinned(0, FileId(0), GO.find("golang:1.22").unwrap() + 11);
        let (_, row) = group(&p, &gp[0], Some(&routed), &mut Table::new(&files)).unwrap();
        let name = row.var.unwrap().variable.unwrap();
        assert_eq!(name.chars().count(), NAME_MAX + 1);
        assert!(name.ends_with('…'));
    }

    /// The group row, the failed use's row and the per-file row of one file
    /// come out together, ordered by line; no row appears twice.
    #[test]
    fn assemble_adds_group_and_failed_rows() {
        let text = format!("{GO}c:\n  image: $X\n");
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        for n in 0..2 {
            let at = m.site_nth("ci.yml", "$GO_IMAGE", n);
            m.use_ok("image", at, "j", vec![var(d, vec![lit.clone()])]);
        }
        m.use_err("image", m.site("ci.yml", "$X"), "c", undefined(), &[]);
        let p = m.build();
        let gp = plans(&p);
        let routed = vec![pinned(0, FileId(0), GO.find("golang:1.22").unwrap() + 11)];
        let per_file = BTreeMap::from([(FileId(0), Ok(Vec::new()))]);
        let states = vec![UseState::default(); p.uses.len()];
        let out = assemble(
            &p,
            &states,
            &gp,
            Merged { routed, per_file },
            &files,
            &BTreeMap::new(),
        );
        let rows = out.files[&FileId(0)].as_ref().unwrap();
        let lines: Vec<(usize, Status)> = rows
            .iter()
            .map(|r| (r.finding.line, r.finding.status))
            .collect();
        assert_eq!(lines, [(1, Status::Pinned), (7, Status::Skipped)]);
    }

    /// §K R3: the rows walk the uses and groups a bounded number of times.
    #[test]
    fn rows_budget() {
        let n = 40;
        let text = "a:\n  image: $X\n".repeat(n);
        let files = MemFiles::new().run("ci.yml", &text);
        let mut m = Model::over(&files);
        for k in 0..n {
            m.use_err(
                "image",
                m.site_nth("ci.yml", "$X", k),
                "j",
                undefined(),
                &[],
            );
        }
        let p = m.build();
        let states = vec![UseState::default(); n];
        let merged = Merged {
            routed: Vec::new(),
            per_file: BTreeMap::new(),
        };
        crate::run::pass::steps::budget(2 * n); // 2 × (uses + groups), no groups here
        let out = assemble(&p, &states, &[], merged, &files, &BTreeMap::new());
        crate::run::pass::steps::budget(usize::MAX);
        assert_eq!(out.files[&FileId(0)].as_ref().unwrap().len(), n);
    }

    /// T26 F5, T30 M2: every use of an exceeded model is `Err` with the
    /// plugin's cause-less text; its row names the limit that was hit, one
    /// text per cause (B.T5b).
    #[test]
    fn exceeded_failed_uses_name_the_cause() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let mut texts = Vec::new();
        for c in [Exceeded::Budget, Exceeded::ScanCut] {
            let p = exceeded(two_failed(&files, "ci.yml", undefined(), undefined()), c);
            let rows = failed(&p, &files);
            let text = exceeded_reason(c);
            let want = [(1, text.to_string()), (3, text.to_string())];
            assert_eq!(reasons(&rows, FileId(0)), want);
            assert!(
                rows[&FileId(0)]
                    .iter()
                    .all(|r| r.finding.status == Status::Skipped)
            );
            texts.push(text);
        }
        assert_ne!(texts[0], texts[1]);
        assert!(!texts.contains(&FAKE_OVER));
    }

    /// T26 N4 (V1d2b.T34): the rows of an exceeded model share their fixed
    /// reason text instead of one copy per row (a dense run file has ~1.4 M).
    #[test]
    fn exceeded_rows_share_the_reason() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let p = exceeded(
            two_failed(&files, "ci.yml", undefined(), undefined()),
            Exceeded::Budget,
        );
        let rows = failed(&p, &files);
        assert_eq!(rows[&FileId(0)].len(), 2);
        for r in &rows[&FileId(0)] {
            let shared = matches!(r.finding.reason, Some(Cow::Borrowed(_)));
            assert!(shared, "{:?}", r.finding.reason);
        }
    }

    /// Guard: with no limit hit the rows keep the plugin's reasons.
    #[test]
    fn not_exceeded_keeps_reasons() {
        let files = MemFiles::new().run("ci.yml", TWO);
        let cycle = Skip::new(ReasonClass::UnknownValue, "variable cycle: $A -> $B -> $A");
        let p = two_failed(&files, "ci.yml", undefined(), cycle.clone());
        assert_eq!(p.exceeded, None);
        let want = [(1, NOT_DEFINED.to_string()), (3, cycle.text.to_string())];
        assert_eq!(reasons(&failed(&p, &files), FileId(0)), want);
    }

    /// `.gitlab-ci.yml` (file 0) and the orphan root `tpl.yml` (file 1)
    /// with `IMG` defined and read there.
    const TPL: &str = "variables:\n  IMG: reg/app:1.0\nbuild:\n  image: $IMG\n";

    fn orphan_model(files: &MemFiles, orphan: bool) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let def_at = m.site("tpl.yml", "reg/app:1.0");
        let lit = m.lit(&def_at);
        let d = m.def("IMG", def_at, "global");
        let at = m.site("tpl.yml", "$IMG");
        m.use_ok("image", at, "build", vec![var(d, vec![lit])]);
        if orphan {
            m.orphan(FileId(1));
        }
        m.build()
    }

    fn orphan_files() -> MemFiles {
        MemFiles::new().run("ci.yml", "x: 1\n").run("tpl.yml", TPL)
    }

    fn pinned_tpl() -> Vec<Routed> {
        vec![pinned(0, FileId(1), TPL.find("reg/app:1.0").unwrap() + 11)]
    }

    /// S51, row 72: a pinned definition in an orphan root's file is listed
    /// (display path, 1-based line).
    #[test]
    fn orphan_pinned_definition_listed() {
        let files = orphan_files();
        let p = orphan_model(&files, true);
        let got = orphans(&p, &plans(&p), &pinned_tpl(), &files);
        assert_eq!(got, [("tpl.yml".to_string(), 2)]);
        let states = vec![UseState::default(); p.uses.len()];
        let m = Merged {
            routed: pinned_tpl(),
            per_file: BTreeMap::new(),
        };
        let out = assemble(&p, &states, &plans(&p), m, &files, &BTreeMap::new());
        assert_eq!(out.orphans, [("tpl.yml".to_string(), 2)]);
    }

    /// Only pinned or updated definitions count: a skipped group, an `ok`
    /// group and a refused one are not listed (listing every orphan
    /// definition is noise).
    #[test]
    fn orphan_unpinned_not_listed() {
        let files = orphan_files();
        let p = orphan_model(&files, true);
        let gp = plans(&p);
        assert!(
            orphans(&p, &gp, &[], &files).is_empty(),
            "no route: skipped"
        );
        let ok = Routed {
            plan: Plan::new(Status::Ok),
            splices: Vec::new(),
            ..pinned_tpl().remove(0)
        };
        assert!(orphans(&p, &gp, &[ok], &files).is_empty());
        let why = Skip::new(
            ReasonClass::Error,
            "internal: edit changes another reference",
        );
        let blocked = Routed {
            row: Some(why),
            splices: Vec::new(),
            ..pinned_tpl().remove(0)
        };
        assert!(orphans(&p, &gp, &[blocked], &files).is_empty());
    }

    /// A pinned definition in a file that is not an orphan root's is not
    /// listed.
    #[test]
    fn non_orphan_not_listed() {
        let files = orphan_files();
        let p = orphan_model(&files, false);
        assert!(orphans(&p, &plans(&p), &pinned_tpl(), &files).is_empty());
    }

    fn row_at(line: usize, col: usize, reference: &str) -> Planned {
        let finding = base("image", line, reference, reference);
        let finding = finding.skipped(Skip::new(ReasonClass::Policy, "p"));
        Planned {
            finding,
            var: None,
            col,
        }
    }

    /// V §5.4 step 9: a file's rows come in line order, then column order
    /// (flow style puts several on one line); equal keys keep their order.
    #[test]
    fn rows_ordered_line_column() {
        let mut rows = vec![
            row_at(4, 9, "late"),
            row_at(2, 30, "b"),
            row_at(2, 5, "a"),
            row_at(2, 30, "b2"),
            row_at(1, 0, "first"),
        ];
        order(&mut rows);
        let refs: Vec<&str> = rows.iter().map(|r| r.finding.reference.as_str()).collect();
        assert_eq!(refs, ["first", "a", "b", "b2", "late"]);
        let files = MemFiles::new().run("ci.yml", "x: 1\n");
        let per_file =
            BTreeMap::from([(FileId(0), Ok(vec![row_at(3, 9, "y"), row_at(3, 2, "x")]))]);
        let m = Merged {
            routed: Vec::new(),
            per_file,
        };
        let out = assemble(
            &Project::<FakeTarget>::default(),
            &[],
            &[],
            m,
            &files,
            &BTreeMap::new(),
        );
        let rows = out.files[&FileId(0)].as_ref().unwrap();
        assert_eq!(rows[0].finding.reference, "x");
    }

    /// V1d3.T18 (D421, §L L5): a site group's pinned row is a use-site row
    /// that names the keys it resolved anyway and the names it read; its
    /// skipped row is a plain use-site row with no keys.
    #[test]
    fn site_group_row_has_resolved_anyway() {
        use crate::policy::anyway::AnywayCase;
        let text = ".tpl:\n  image: reg.example.com/app:1.2\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "reg.example.com/app:1.2");
        for job in ["a", "b"] {
            m.use_ok("image", at.clone(), job, vec![m.lit(&at)]);
        }
        let p = m.build();
        let end = text.find("reg.example.com/app:1.2").unwrap() + "reg.example.com/app:1.2".len();
        let mut gp = plans(&p);
        gp[0].anyway = vec![AnywayCase::DifferentArtifacts, AnywayCase::OtherReaders];
        gp[0].names = vec!["SVC_VERSION".to_string()];
        let routed = pinned(0, FileId(0), end);
        let (_, row) = group(&p, &gp[0], Some(&routed), &mut Table::new(&files)).unwrap();
        let want = VarKeys {
            variable: None,
            uses: Vec::new(),
            resolved_anyway: vec!["different-artifacts", "other-readers"],
            names: vec!["SVC_VERSION".to_string()],
        };
        assert_eq!(row.var, Some(want));
        assert_eq!(row.finding.status, Status::Pinned);
        let why = Skip::new(ReasonClass::Outside, "outside");
        gp[0].row = Some(why.clone());
        let skipped = group(&p, &gp[0], None, &mut Table::new(&files)).unwrap().1;
        assert_eq!(skipped.finding.status, Status::Skipped);
        assert_eq!(skipped.var, None);
    }

    const E_CI: &str =
        "variables:\n  TAG: \"1.0\"\na:\n  image: reg/app:$TAG\nb:\n  image: reg/api:$TAG\n";
    const E_USES: &str = "a:\n  image: reg/app:$TAG\nb:\n  image: reg/api:$TAG\n";

    fn e_why() -> Skip {
        Skip::new(ReasonClass::Follow, "include x is not read")
    }

    /// Case E (D494): `TAG` defined in `def_file`, read by a restored lent
    /// use (index 0, `Err`: its VD5 failure) and an ordinary one (1), or
    /// by the restored one alone. The group of the definition holds both.
    fn e_model(
        files: &MemFiles,
        def_file: &str,
        ordinary: bool,
    ) -> (Project<FakeTarget>, GroupPlan) {
        let mut m = Model::over(files);
        let def_at = m.site(def_file, "\"1.0\"");
        let lit = m.lit(&def_at);
        let d = m.def("TAG", def_at.clone(), "global");
        let parts = vec![var(d, vec![lit.clone()])];
        let a = m.site("ci.yml", "reg/app:$TAG");
        let mut uses = vec![m.use_unseen("image", a, "a", e_why(), parts.clone())];
        if ordinary {
            let b = m.site("ci.yml", "reg/api:$TAG");
            uses.push(m.use_ok("image", b, "b", parts));
        }
        let group = crate::share::Group {
            site: def_at,
            def: Some(DefId(0)),
            class: Class::Variable,
            uses,
            mark: None,
        };
        (m.build(), GroupPlan::new(group))
    }

    fn also_used() -> Skip {
        Skip::new(
            ReasonClass::Shared,
            "$TAG is also used at ci.yml:9 (pushed by script:)",
        )
    }

    /// D494: a group with a restored (`Err`) member and an ordinary one
    /// shows the ordinary member's reference at its definition, and the
    /// restored use keeps its own VD5 row at its use site.
    #[test]
    fn restored_e_use_keeps_vd5_row() {
        let files = MemFiles::new().run("ci.yml", E_CI);
        let (p, mut gp) = e_model(&files, "ci.yml", true);
        gp.outcomes = vec![Outcome::AlsoUsed(also_used())];
        gp.row = Some(also_used());
        let mut t = Table::new(&files);
        let (file, row) = group(&p, &gp, None, &mut t).expect("a row");
        assert_eq!(
            (file, row.finding.line, row.finding.status),
            (FileId(0), 1, Status::Skipped)
        );
        assert_eq!(
            row.finding.reference, "1.0",
            "the ordinary member's, not the restored use's"
        );
        let out = assemble(
            &p,
            &[],
            &[gp],
            Merged {
                routed: Vec::new(),
                per_file: BTreeMap::new(),
            },
            &files,
            &BTreeMap::new(),
        );
        let rows = out.files[&FileId(0)].as_ref().unwrap();
        let texts: Vec<_> = rows
            .iter()
            .map(|r| {
                (
                    r.finding.line,
                    r.finding.reason.as_deref().unwrap_or_default().to_string(),
                )
            })
            .collect();
        assert!(
            texts.contains(&(3, "include x is not read".to_string())),
            "{texts:?}"
        );
        assert_eq!(
            rows.len(),
            2,
            "the group row and the restored use's: {texts:?}"
        );
    }

    /// D494: a definition outside the run files puts the group's row at its
    /// first use in a run file that is not restored.
    #[test]
    fn group_row_at_definition_not_at_restored_use() {
        let files = MemFiles::new()
            .run("ci.yml", E_USES)
            .repo("ctx.yml", "variables:\n  TAG: \"1.0\"\n");
        let (p, mut gp) = e_model(&files, "ctx.yml", true);
        gp.row = Some(also_used());
        let mut t = Table::new(&files);
        let (file, row) = group(&p, &gp, None, &mut t).expect("a row");
        assert_eq!(file, FileId(0));
        assert_eq!(
            row.finding.line, 3,
            "use b (line 4), not the restored use a (line 2)"
        );
    }

    /// L4: every member restored and a definition: the group keeps its row
    /// at the definition (S60's script-reader variant), reference = the
    /// token written there.
    #[test]
    fn all_restored_definition_group_keeps_row() {
        let files = MemFiles::new().run("ci.yml", E_CI);
        let (p, mut gp) = e_model(&files, "ci.yml", false);
        gp.outcomes = vec![Outcome::AlsoUsed(also_used())];
        gp.row = Some(also_used());
        let (file, row) = group(&p, &gp, None, &mut Table::new(&files)).expect("a row");
        assert_eq!(
            (file, row.finding.line, row.finding.status),
            (FileId(0), 1, Status::Skipped)
        );
        assert_eq!(row.finding.reference, "1.0");
        assert_eq!(row.var.and_then(|v| v.variable).as_deref(), Some("TAG"));
    }

    /// D613: no group row when every member is restored and the row is the
    /// group's own E skip; none for a group with no definition either (its
    /// uses' rows stand).
    #[test]
    fn unseen_only_row_not_repeated_at_definition() {
        let files = MemFiles::new().run("ci.yml", E_CI);
        let (p, mut gp) = e_model(&files, "ci.yml", false);
        gp.outcomes = vec![Outcome::Unseen(e_why())];
        gp.row = Some(e_why());
        assert!(group(&p, &gp, None, &mut Table::new(&files)).is_none());
        let (p, mut gp) = e_model(&files, "ci.yml", false);
        (gp.group.def, gp.group.site) = (None, p.uses[0].at.clone());
        gp.row = Some(also_used());
        assert!(group(&p, &gp, None, &mut Table::new(&files)).is_none());
    }

    /// D492: an ordinary use-site group maintained under case E (names, no
    /// `anyway`) says `unseen-include` and the names its use read.
    #[test]
    fn ordinary_e_group_row_has_unseen_suffix() {
        let text = "a:\n  image: reg/lit:1.0\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "reg/lit:1.0");
        m.use_ok("image", at.clone(), "a", vec![m.lit(&at)]);
        let p = m.build();
        let end = text.find("reg/lit:1.0").unwrap() + "reg/lit:1.0".len();
        let mut gp = plans(&p);
        gp[0].names = vec!["REG".to_string()];
        gp[0].unseen = true;
        let routed = pinned(0, FileId(0), end);
        let (_, row) = group(&p, &gp[0], Some(&routed), &mut Table::new(&files)).unwrap();
        let keys = row.var.expect("keys");
        assert_eq!(keys.resolved_anyway, vec!["unseen-include"]);
        assert_eq!(keys.names, vec!["REG".to_string()]);
        // T17d: the marker, not `names`, makes the row case E: a lent use
        // that reads no name (blanket key, D615) still says so.
        gp[0].names.clear();
        let (_, row) = group(&p, &gp[0], Some(&routed), &mut Table::new(&files)).unwrap();
        let keys = row.var.expect("keys");
        assert_eq!(keys.resolved_anyway, vec!["unseen-include"]);
        assert!(keys.names.is_empty());
    }

    /// T18e (security N): a name read under case E is repository text: it
    /// is cut at `NAME_MAX` chars like a variable name.
    #[test]
    fn e_row_names_are_clipped() {
        let text = "a:\n  image: reg/lit:1.0\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "reg/lit:1.0");
        m.use_ok("image", at.clone(), "a", vec![m.lit(&at)]);
        let p = m.build();
        let end = text.find("reg/lit:1.0").unwrap() + "reg/lit:1.0".len();
        let mut gp = plans(&p);
        gp[0].names = vec!["N".repeat(NAME_MAX + 10)];
        gp[0].unseen = true;
        let routed = pinned(0, FileId(0), end);
        let (_, row) = group(&p, &gp[0], Some(&routed), &mut Table::new(&files)).unwrap();
        let names = row.var.expect("keys").names;
        assert_eq!(names.len(), 1);
        assert_eq!(names[0].chars().count(), NAME_MAX + 1);
        assert!(names[0].ends_with('…'));
    }

    /// V1d3.T18: a dissolved group has no row of its own; its uses belong
    /// to its site groups (§F.2).
    #[test]
    fn dissolved_group_emits_no_row() {
        let text = ".tpl:\n  image: reg.example.com/app:1.2\n";
        let files = MemFiles::new().run("ci.yml", text);
        let mut m = Model::over(&files);
        let at = m.site("ci.yml", "reg.example.com/app:1.2");
        m.use_ok("image", at.clone(), "a", vec![m.lit(&at)]);
        let p = m.build();
        let mut gp = plans(&p);
        gp[0].row = Some(Skip::new(ReasonClass::Outside, "outside"));
        gp[0].dissolved = true;
        assert!(group(&p, &gp[0], None, &mut Table::new(&files)).is_none());
    }

    use super::super::fake::FakeModel;
    use super::super::guard::support::{
        EXFIL, LABEL, MARKER, VARS, ctx, exfil, guarded, site_in, with_followed,
    };

    /// The composed and written texts of [`exfil`]'s use.
    const COMPOSED: &str = "evil.example.com/x:glpat-secret::-1";
    const WRITTEN: &str = "evil.example.com/x:$T-1";

    /// D502, row 61 (VD62): the row of a group the guard skipped shows the
    /// reference as written at the use site, never the composed text.
    #[tokio::test]
    async fn guarded_row_reference_as_written() {
        let base = MemFiles::new().run("ci.yml", EXFIL);
        let (files, ext) = with_followed(&base, VARS);
        let fake = FakeModel::new(vec![exfil(&files, ext)]);
        let (p, _, gp) = guarded(&fake, &ctx(&[], &[], false), &files, |_| {}).await;
        assert_eq!(
            gp[0].row.as_ref().map(|s| s.class),
            Some(ReasonClass::Trust)
        );
        let (file, row) = group(&p, &gp[0], None, &mut Table::new(&files)).expect("a row");
        let f = &row.finding;
        assert_eq!((file, f.status), (FileId(0), Status::Skipped));
        assert_eq!((f.reference.as_str(), f.old.as_str()), (WRITTEN, WRITTEN));
        assert!(!format!("{row:?}").contains(MARKER), "{row:?}");
    }

    /// D502: the `policy` debug line names a use by its site only (a use
    /// in a followed file by `<label>:<line>`), never by its text.
    #[tokio::test]
    async fn guarded_debug_line_as_written() {
        let base = MemFiles::new().run("ci.yml", EXFIL);
        let (files, ext) = with_followed(&base, VARS);
        let mut p = exfil(&files, ext);
        let mut m = Model::over(&files);
        let img = site_in(&files, ext, "evil.example.com/y:2");
        m.use_ok("image", img.clone(), "k", vec![m.lit(&img)]);
        p.uses.extend(m.build().uses);
        let fake = FakeModel::new(vec![p]);
        let mut ctx = ctx(&[], &[], false);
        let lines: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let sink = std::sync::Arc::clone(&lines);
        ctx.env.net.trace =
            crate::net::Trace::to(move |l| sink.lock().unwrap().push(l.to_string()));
        guarded(&fake, &ctx, &files, |_| {}).await;
        let lines = lines.lock().unwrap().clone();
        let policy: Vec<&String> = lines.iter().filter(|l| l.starts_with("policy ")).collect();
        assert_eq!(policy.len(), 2, "{lines:?}");
        assert!(policy[0].starts_with("policy ci.yml:2 "), "{policy:?}");
        assert!(
            policy[1].starts_with(&format!("policy {LABEL}:3 ")),
            "{policy:?}"
        );
        for l in &lines {
            assert!(!l.contains(MARKER) && !l.contains("/y:2"), "{l}");
        }
    }

    /// Guard: a looked-up group holding followed text keeps BA's row (the
    /// composed text was sent to a trusted destination).
    #[tokio::test]
    async fn looked_up_group_unchanged() {
        let base = MemFiles::new().run("ci.yml", EXFIL);
        let (files, ext) = with_followed(&base, VARS);
        let fake = FakeModel::new(vec![exfil(&files, ext)]);
        let trusted = ctx(&["evil.example.com"], &[], false);
        let (p, _, gp) = guarded(&fake, &trusted, &files, |_| {}).await;
        assert_eq!((gp[0].row.clone(), gp[0].rep), (None, Some(0)));
        let end = EXFIL.find(WRITTEN).unwrap() + WRITTEN.len();
        let routed = pinned(0, FileId(0), end);
        let row = group(&p, &gp[0], Some(&routed), &mut Table::new(&files));
        let f = row.expect("a row").1.finding;
        assert_eq!((f.reference.as_str(), f.old.as_str()), (COMPOSED, WRITTEN));
        assert_eq!(f.status, Status::Pinned);
    }

    /// D466 (VD56): a group's `uses` marks a use in a followed file
    /// `external` (its `<label>:<line>` only).
    #[test]
    fn var_keys_external_use() {
        let base = MemFiles::new().run("ci.yml", GO);
        let (files, ext) = with_followed(&base, "k:\n  image: $GO_IMAGE\n");
        let mut m = Model::over(&files);
        let def_at = m.site("ci.yml", "golang:1.22");
        let lit = m.lit(&def_at);
        let d = m.def("GO_IMAGE", def_at, "global");
        let a = m.site_nth("ci.yml", "$GO_IMAGE", 0);
        m.use_ok("image", a, "a", vec![var(d, vec![lit.clone()])]);
        let k = site_in(&files, ext, "$GO_IMAGE");
        m.use_ok("image", k, "k", vec![var(d, vec![lit])]);
        let p = m.build();
        let gp = plans(&p);
        let end = GO.find("golang:1.22").unwrap() + "golang:1.22".len();
        let routed = pinned(0, FileId(0), end);
        let row = group(&p, &gp[0], Some(&routed), &mut Table::new(&files));
        let keys = row.expect("a row").1.var.expect("variable keys");
        let followed = UseAt::new(LABEL.to_string(), 2, ext);
        assert!(followed.external);
        assert_eq!(keys.uses, vec![at("ci.yml", 4), followed]);
    }
}
