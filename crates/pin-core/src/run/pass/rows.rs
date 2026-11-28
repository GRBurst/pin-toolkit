//! Steps 9–10 of the pass (V §5.4, §8; D401–D403): one row per group at
//! its edit site, skipped and failed rows per use site, orphans, and the
//! order of a file's rows. Lane W.

use std::collections::BTreeMap;

use crate::edit::{self, Splice};
use crate::files::ProjectFile;
use crate::origin::{DefId, FileId, Project, Site};
use crate::plugin::{Finding, ProjectFiles};
use crate::report::{Notice, ReasonClass, Skip, Status, UseAt, VarKeys};
use crate::share::{NAME_MAX, Outcome, clip};
use crate::text::LineIndex;

use super::{GroupPlan, Merged, PassOut, Planned, Routed, UseState};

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
    // VD38: a conflict is the first outcome, and `unresolved` (V §5.6).
    let conflict = matches!(gp.outcomes.first(), Some(Outcome::Conflict(c)) if c == why);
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
    let fate = fate(gp, routed)?;
    let g = &gp.group;
    let first = &project.uses[*g.uses.first()?];
    let at_site = table.in_run(g.site.file);
    let site = if at_site {
        &g.site
    } else {
        let run = |&&i: &&usize| table.in_run(project.uses[i].at.file);
        &project.uses[*g.uses.iter().find(run)?].at
    };
    let reference = first.value.as_ref().map(|c| c.text()).unwrap_or_default();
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
    let var = var_keys(project, gp, site, table);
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
        .map(|at| UseAt {
            file: table.display(at.file),
            line: at.line + 1,
        })
        .collect();
    uses.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    uses.dedup();
    let here = UseAt {
        file: table.display(site.file),
        line: site.line + 1,
    };
    if uses.iter().all(|u| *u == here) {
        uses.clear();
    }
    (variable.is_some() || !uses.is_empty()).then_some(VarKeys {
        variable,
        uses,
        resolved_anyway: Vec::new(),
    })
}

/// Steps 9–10 (D401–D403; §F.13): the rows of every run file (per-file,
/// group, skip and failed rows, ordered by line and column) and the
/// orphans. Stub: the per-file rows only.
pub(crate) fn assemble<T>(
    _project: &Project<T>,
    _states: &[UseState],
    _groups: &[GroupPlan],
    m: Merged,
    _files: &dyn ProjectFiles,
) -> PassOut {
    PassOut {
        files: m.per_file,
        orphans: Vec::new(),
    }
}

/// One `skipped` row per distinct (use site, reason) for every `Err` use
/// in a run file (delta review H1; `exceeded_reason(c)` when the model
/// exceeded, B.T5b). Stub: none.
pub(crate) fn failed<T>(
    _project: &Project<T>,
    _files: &dyn ProjectFiles,
) -> BTreeMap<FileId, Vec<Planned>> {
    BTreeMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Splice;
    use crate::files::MemFiles;
    use crate::origin::{Class, Part, Plan};
    use crate::report::{ReasonClass, Skip, Status, UseAt, VarKeys};
    use crate::run::pass::fake::{FakeTarget, Model, var};
    use crate::share::{Outcome, Seen, groups};

    const DIGEST: &str = "@sha256:abc";

    /// The groups of `p` as the driver plans them: first use represents,
    /// nothing refused.
    fn plans(p: &Project<FakeTarget>) -> Vec<GroupPlan> {
        let seen = vec![Seen::default(); p.uses.len()];
        let gs = groups(p, &seen);
        let plan = |g: crate::share::Group| GroupPlan {
            rep: g.uses.first().copied(),
            group: g,
            outcomes: Vec::new(),
            row: None,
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
        assert_eq!(f.reason.as_deref(), Some(why.text.as_str()));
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
        assert_eq!(f.reason.as_deref(), Some(why.text.as_str()));
        assert_eq!((f.new.as_deref(), f.edits.len()), (None, 0));
        let odd = Routed {
            plan: Plan::new(Status::Pinned),
            ..blocked
        };
        let (_, row) = group(&p, &gp[0], Some(&odd), &mut t).unwrap();
        assert_eq!(row.finding.status, Status::Skipped);
        assert_eq!(row.finding.new, None);
    }
}
