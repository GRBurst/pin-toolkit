//! Step 7 of the pass (V §5.4; D397, D399; VD16): every planned splice
//! applied, the model built again over the edited files, and a file whose
//! edits change another reference loses its edits. Lane T.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use crate::edit::{Splice, coalesce_comments};
use crate::files::Overlay;
use crate::origin::{DefId, Definition, FileId, Leaf, Project, Site, TextEdit, Use};
use crate::plugin::{Plugin, ProjectEnv};
use crate::run::apply_edits;

use super::{Merged, PassIn};

/// The reason of every edit a failed post-check blocks (V §5.4 step 7).
const CHANGED: &str = "internal: edit changes another reference";

/// Step 7 (D397, D399; §F.12): the post-check of every planned splice in
/// the files a use reads, with a second round after `drop_pins` (bound to
/// `merge::def_pins` by the driver).
pub(crate) fn check<P: Plugin>(
    p: &P,
    i: &PassIn<'_>,
    env: &ProjectEnv,
    first: &Project<P::Target>,
    mut m: Merged,
    _drop_pins: &dyn Fn(&mut Merged, &BTreeSet<usize>),
) -> Merged {
    let read = read_files(first);
    round(p, i, env, first, &mut m, &read);
    m
}

/// One round: the files of `read` with an edit (`E`) applied as they would
/// be written, the second model built over them and compared with `first`;
/// a failure blocks every file of `E`. `false`: it failed.
fn round<P: Plugin>(
    p: &P,
    i: &PassIn<'_>,
    env: &ProjectEnv,
    first: &Project<P::Target>,
    m: &mut Merged,
    read: &BTreeSet<FileId>,
) -> bool {
    let edited: Vec<(FileId, Arc<str>)> = (read.iter())
        .filter_map(|&id| {
            let findings = m.file_findings(id);
            if findings.iter().all(|f| f.edits.is_empty()) {
                return None;
            }
            let text = i.files.file(id)?.text.as_deref().ok()?;
            Some((id, Arc::from(apply_edits(text, &findings))))
        })
        .collect();
    if edited.is_empty() {
        return true;
    }
    let e: BTreeSet<FileId> = edited.iter().map(|(id, _)| *id).collect();
    let second = p.project(&Overlay::new(i.files, &edited), env, i.sel);
    let splices = Splices::of(m, &e);
    let ok = second.is_some_and(|second| changed(first, &second, m, &splices).is_empty());
    if !ok {
        m.block(&e, CHANGED);
    }
    ok
}

/// A use that fails the check: of the first model, or new in the second.
#[derive(Debug, Clone, Copy)]
enum Changed {
    First(usize),
    Second(usize),
}

/// The uses that fail (V §5.4 step 7): (a) a use of an edited group that
/// does not compose to its planned text; (b) any other use whose key, shifted
/// through the splices, composes differently, is missing, or is new.
fn changed<T>(first: &Project<T>, second: &Project<T>, m: &Merged, sp: &Splices) -> Vec<Changed> {
    let mut by_key: BTreeMap<(FileId, usize), VecDeque<usize>> = BTreeMap::new();
    for (j, u) in second.uses.iter().enumerate() {
        tick();
        let key = (u.at.file, u.at.span.start);
        by_key.entry(key).or_default().push_back(j);
    }
    let mut out = Vec::new();
    for (k, u) in first.uses.iter().enumerate() {
        tick();
        let key = (u.at.file, sp.shift(u.at.file, u.at.span.start));
        let got = by_key.get_mut(&key).and_then(|q| q.pop_front());
        let got = got.map(|j| (&second.uses[j].context, composed(&second.uses[j])));
        let want = expected(u, m, sp).map(|w| (&u.context, w));
        if want.is_none() || got != want {
            out.push(Changed::First(k));
        }
    }
    out.extend(by_key.into_values().flatten().map(Changed::Second));
    out
}

/// What use `u` must compose to after the edits: its planned text when its
/// tail holds a splice of an edited group (the old text with the group's
/// plan applied), else its old value. `None`: the plan does not apply.
fn expected<T>(u: &Use<T>, m: &Merged, sp: &Splices) -> Option<Result<String, String>> {
    let Ok(c) = &u.value else {
        return Some(composed(u));
    };
    let group = match c.tail() {
        Some(Leaf::Literal { at, .. }) => sp.group_in(at),
        _ => None,
    };
    match group {
        Some(r) => planned(&c.text(), &m.routed[r].plan.edits).map(Ok),
        None => Some(composed(u)),
    }
}

/// A use's value as compared: its text, or why it has none.
fn composed<T>(u: &Use<T>) -> Result<String, String> {
    match &u.value {
        Ok(c) => Ok(c.text()),
        Err(f) => Err(f.reason.text.clone()),
    }
}

/// `text` with `edits` applied (ranges of `text`, not overlapping).
fn planned(text: &str, edits: &[TextEdit]) -> Option<String> {
    let mut edits: Vec<&TextEdit> = edits.iter().collect();
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    let (mut out, mut at) = (String::new(), 0);
    for e in edits {
        out.push_str(text.get(at..e.range.start)?);
        out.push_str(&e.with);
        at = e.range.end;
    }
    out.push_str(text.get(at..)?);
    Some(out)
}

/// `R`: the files of every use's site and of the definitions it reads.
fn read_files<T>(p: &Project<T>) -> BTreeSet<FileId> {
    let mut out = BTreeSet::new();
    for u in &p.uses {
        tick();
        out.extend(scalars(p, u).map(|s| s.file));
    }
    out
}

/// The scalars `u` reads: its own site and its definitions' sites.
fn scalars<'p, T>(p: &'p Project<T>, u: &'p Use<T>) -> impl Iterator<Item = &'p Site> {
    let defs = match &u.value {
        Ok(c) => c.defs(),
        Err(f) => f.defs.clone(),
    };
    let defs = defs.into_iter().filter_map(|d| def_of(p, d));
    std::iter::once(&u.at).chain(defs.map(|d| &d.at))
}

fn def_of<T>(p: &Project<T>, id: DefId) -> Option<&Definition> {
    let direct = p.defs.get(id.0 as usize).filter(|d| d.id == id);
    direct.or_else(|| p.defs.iter().find(|d| d.id == id))
}

/// The splices of the edited files: as written (coalesced, sorted), for
/// shifting offsets, and each with its routed group (`None`: per-file),
/// for finding what a scalar holds.
struct Splices {
    files: BTreeMap<FileId, FileSplices>,
}

struct FileSplices {
    /// Written splices by start, with the length change of all before.
    written: Vec<(Splice, isize)>,
    /// Every splice's range and owner, by start.
    owned: Vec<(usize, usize, Option<usize>)>,
}

impl Splices {
    fn of(m: &Merged, e: &BTreeSet<FileId>) -> Self {
        let files = e.iter().map(|&id| (id, FileSplices::of(m, id))).collect();
        Self { files }
    }

    /// Offset `at` of file `id` after the splices that end at or before it.
    fn shift(&self, id: FileId, at: usize) -> usize {
        let Some(f) = self.files.get(&id) else {
            return at;
        };
        let n = f.written.partition_point(|(s, _)| s.end <= at);
        let before = n
            .checked_sub(1)
            .map_or(0, |k| f.written[k].1 + delta(&f.written[k].0));
        at.saturating_add_signed(before)
    }

    /// The routed group with a splice inside `at` (its end included).
    fn group_in(&self, at: &Site) -> Option<usize> {
        self.inside(at.file, at.span.start, at.span.end)
            .find_map(|o| o)
    }

    /// The owners of the splices inside `start..=end` of file `id`.
    fn inside(
        &self,
        id: FileId,
        start: usize,
        end: usize,
    ) -> impl Iterator<Item = Option<usize>> + '_ {
        let owned = self.files.get(&id).map_or(&[][..], |f| &f.owned[..]);
        let from = owned.partition_point(|o| o.0 < start);
        let hits = owned[from..].iter().take_while(move |o| o.0 <= end);
        hits.filter(move |o| o.1 <= end).map(|o| o.2)
    }
}

impl FileSplices {
    fn of(m: &Merged, id: FileId) -> Self {
        let mut owned: Vec<(usize, usize, Option<usize>)> = Vec::new();
        let mut all: Vec<Splice> = Vec::new();
        if let Some(Ok(rows)) = m.per_file.get(&id) {
            for s in rows.iter().flat_map(|p| &p.finding.edits) {
                owned.push((s.start, s.end, None));
                all.push(s.clone());
            }
        }
        for (r, routed) in m.routed.iter().enumerate() {
            for (_, s) in routed.splices.iter().filter(|(f, _)| *f == id) {
                owned.push((s.start, s.end, Some(r)));
                all.push(s.clone());
            }
        }
        owned.sort();
        let mut sorted = coalesce_comments(all);
        sorted.sort_by_key(|s| (s.start, s.end));
        let mut sum = 0;
        let written = sorted
            .into_iter()
            .map(|s| {
                let before = sum;
                sum += delta(&s);
                (s, before)
            })
            .collect();
        Self { written, owned }
    }
}

/// The length change of one splice.
fn delta(s: &Splice) -> isize {
    s.text.len() as isize - (s.end - s.start) as isize
}

/// One step of a walk (the test-only budget of `pass::steps`, §K R3).
fn tick() {
    #[cfg(test)]
    super::steps::tick();
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::edit::Splice;
    use crate::files::MemFiles;
    use crate::origin::{Composed, FileId, Part, Plan};
    use crate::plugin::Finding;
    use crate::report::{Notice, ReasonClass, Skip, Status};
    use crate::run::pass::fake::{FakeModel, FakeTarget, Model, fake_digest, pin_plan, sel, var};
    use crate::run::pass::{Planned, Routed};

    const CHANGED: &str = "internal: edit changes another reference";

    /// Definition `name` at the scalar `token` of `rel` and a use
    /// `use_token` reading it whole; the use's index.
    fn def_use(m: &mut Model, rel: &str, name: &str, token: &str, use_token: &str) -> usize {
        let at = m.site(rel, token);
        let lit = m.lit(&at);
        let d = m.def(name, at, "global");
        let use_at = m.site(rel, use_token);
        m.use_ok("image", use_at, name, vec![var(d, vec![lit])])
    }

    /// Use `k` composed as the literal `text` at its own site.
    fn recompose(p: &mut Project<FakeTarget>, k: usize, text: &str) {
        let at = p.uses[k].at.clone();
        let text = text.to_string();
        let parts = vec![Part::Literal {
            at,
            range: 0..text.len(),
            text,
        }];
        p.uses[k].value = Ok(Composed { parts });
    }

    /// `token` of `text` with `@<fake digest of token>` appended (the n-th
    /// occurrence), and the insertion that does it.
    fn pinned(text: &str, token: &str) -> (String, Splice) {
        let at = text.find(token).unwrap() + token.len();
        let pin = format!("@{}", fake_digest(token));
        let mut out = text.to_string();
        out.insert_str(at, &pin);
        (out, Splice::insert(at, pin))
    }

    /// A per-file pin made by `s` (line 1).
    fn pin(s: Splice) -> Planned {
        Planned::plain(Finding {
            line: 1,
            kind: "image",
            reference: String::new(),
            old: String::new(),
            new: Some(s.text.clone()),
            status: Status::Pinned,
            reason: None,
            reason_class: None,
            edits: vec![s],
            follow_up: None,
            notice: Notice::Plain,
        })
    }

    /// Group `group` pinned by `plan` with `splices`.
    fn routed(group: usize, plan: Plan, splices: Vec<(FileId, Splice)>) -> Routed {
        Routed {
            group,
            plan,
            splices,
            row: None,
        }
    }

    fn merged(routed: Vec<Routed>, pins: Vec<(FileId, Planned)>) -> Merged {
        let mut per_file: BTreeMap<FileId, _> = BTreeMap::new();
        for (id, p) in pins {
            let rows: &mut Result<Vec<Planned>, _> = per_file.entry(id).or_insert(Ok(Vec::new()));
            rows.as_mut().unwrap().push(p);
        }
        Merged { routed, per_file }
    }

    /// The first model, built through the fake (it counts and lives).
    fn first_of(fake: &FakeModel, files: &MemFiles) -> Project<FakeTarget> {
        fake.project(files, &ProjectEnv::default(), &sel()).unwrap()
    }

    fn run_with(
        fake: &FakeModel,
        files: &MemFiles,
        first: &Project<FakeTarget>,
        m: Merged,
        drop_pins: &dyn Fn(&mut Merged, &BTreeSet<usize>),
    ) -> Merged {
        let (env, sel) = (ProjectEnv::default(), sel());
        let i = PassIn {
            files,
            env: &env,
            sel: &sel,
            concurrency: 1,
        };
        check(fake, &i, &env, first, m, drop_pins)
    }

    fn run(fake: &FakeModel, files: &MemFiles, first: &Project<FakeTarget>, m: Merged) -> Merged {
        run_with(fake, files, first, m, &|_, _| {})
    }

    fn assert_blocked(r: &Routed) {
        assert!(r.splices.is_empty(), "{r:?}");
        assert_eq!(r.row, Some(Skip::new(ReasonClass::Error, CHANGED)));
    }

    fn assert_pin_blocked(m: &Merged, id: FileId) {
        let rows = m.per_file[&id].as_ref().unwrap();
        for p in rows {
            assert_eq!(p.finding.status, Status::Unresolved, "{p:?}");
            assert_eq!(p.finding.reason.as_deref(), Some(CHANGED));
            assert!(p.finding.edits.is_empty());
        }
    }

    const CI: &str = "variables:\n  GO_IMAGE: golang:1.22\n  OTHER: alpine:3.20\na:\n  image: $GO_IMAGE\nb:\n  image: $OTHER\n";

    /// `a: $GO_IMAGE` (use 0) and `b: $OTHER` (use 1) over `files`, the
    /// definitions written as `go` and `other`.
    fn two_uses(files: &MemFiles, go: &str, other: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        def_use(&mut m, "ci.yml", "GO_IMAGE", go, "$GO_IMAGE");
        def_use(&mut m, "ci.yml", "OTHER", other, "$OTHER");
        m.build()
    }

    /// `CI` with `GO_IMAGE` pinned, its fake second model, and the group.
    fn go_pinned() -> (MemFiles, Project<FakeTarget>, Routed) {
        let (text, s) = pinned(CI, "golang:1.22");
        let edited = MemFiles::new().run("ci.yml", &text);
        let go = format!("golang:1.22@{}", fake_digest("golang:1.22"));
        let second = two_uses(&edited, &go, "alpine:3.20");
        let group = routed(0, pin_plan("golang:1.22"), vec![(FileId(0), s)]);
        (edited, second, group)
    }

    /// Guard (M4a): nothing routed and no per-file edit in a file a use
    /// reads: no second model.
    #[test]
    fn no_edit_no_second_model() {
        let files = MemFiles::new().run("ci.yml", CI);
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20")]);
        let first = first_of(&fake, &files);
        let m = merged(Vec::new(), Vec::new());
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 1);
    }

    /// Guard (M4a): a per-file pin only in a file no use reads.
    #[test]
    fn per_file_pin_outside_read_files_no_second_model() {
        let other = "c:\n  image: busybox:1.36\n";
        let files = MemFiles::new().run("ci.yml", CI).run("other.yml", other);
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20")]);
        let first = first_of(&fake, &files);
        let (_, s) = pinned(other, "busybox:1.36");
        let m = merged(Vec::new(), vec![(FileId(1), pin(s))]);
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 1);
    }

    /// A per-file pin in a file a use reads is checked (Q2): the second
    /// model sees it; the uses after it shift and stay unchanged.
    #[test]
    fn per_file_pin_in_read_file_is_checked() {
        let text = format!("c:\n  image: busybox:1.36\n{CI}");
        let files = MemFiles::new().run("ci.yml", &text);
        let (written, s) = pinned(&text, "busybox:1.36");
        let edited = MemFiles::new().run("ci.yml", &written);
        let first = two_uses(&files, "golang:1.22", "alpine:3.20");
        let fake = FakeModel::new(vec![first, two_uses(&edited, "golang:1.22", "alpine:3.20")]);
        let first = first_of(&fake, &files);
        let m = merged(Vec::new(), vec![(FileId(0), pin(s))]);
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 2);
        assert_eq!(fake.seen.lock().unwrap()[1][&FileId(0)], written);
    }

    const Q2: &str =
        "variables:\n  IMG: reg.example.com/app\n  TAG: \"1.0\"\nb:\n  image: $IMG:$TAG\n";

    /// `b: $IMG:$TAG` over `files`, `IMG` and `TAG` written as given.
    fn q2_model(files: &MemFiles, img: &str, tag: &str) -> Project<FakeTarget> {
        let mut m = Model::over(files);
        let img_at = m.site("ci.yml", img);
        let img_lit = m.lit(&img_at);
        let i = m.def("IMG", img_at, "global");
        let tag_at = m.site("ci.yml", tag);
        let tag_lit = m.lit(&tag_at);
        let t = m.def("TAG", tag_at, "global");
        let at = m.site("ci.yml", "$IMG:$TAG");
        let colon = Part::Literal {
            at: at.clone(),
            range: 4..5,
            text: ":".to_string(),
        };
        let parts = vec![var(i, vec![img_lit]), colon, var(t, vec![tag_lit])];
        m.use_ok("image", at, "b", parts);
        m.build()
    }

    /// Q2 of §L.3: a per-file pin at `IMG` changes the composed text of the
    /// group `TAG`'s use; the post-check applies both kinds of splice and
    /// blocks the file.
    #[test]
    fn per_file_splice_changing_composed_use_fails() {
        let files = MemFiles::new().run("ci.yml", Q2);
        let (text, img_pin) = pinned(Q2, "reg.example.com/app");
        let tag_at = Q2.find("1.0").unwrap() + 3;
        let d2 = format!("@{}", fake_digest("reg.example.com/app:1.0"));
        let mut written = text.clone();
        written.insert_str(tag_at + img_pin.text.len(), &d2);
        let edited = MemFiles::new().run("ci.yml", &written);
        let img = format!("reg.example.com/app@{}", fake_digest("reg.example.com/app"));
        let tag = format!("\"1.0{d2}\"");
        let fake = FakeModel::new(vec![
            q2_model(&files, "reg.example.com/app", "\"1.0\""),
            q2_model(&edited, &img, &tag),
        ]);
        let first = first_of(&fake, &files);
        let group = routed(
            0,
            pin_plan("reg.example.com/app:1.0"),
            vec![(FileId(0), Splice::insert(tag_at, d2))],
        );
        let out = run(
            &fake,
            &files,
            &first,
            merged(vec![group], vec![(FileId(0), pin(img_pin))]),
        );
        assert_eq!(fake.seen.lock().unwrap()[1][&FileId(0)], written);
        assert_blocked(&out.routed[0]);
        assert_pin_blocked(&out, FileId(0));
    }

    /// The edited group's use composes to its planned text; the other use
    /// is unchanged: every splice is kept.
    #[test]
    fn post_check_accepts_planned_text() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (_, second, group) = go_pinned();
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
        let first = first_of(&fake, &files);
        let m = merged(vec![group], Vec::new());
        assert_eq!(run(&fake, &files, &first, m.clone()), m);
        assert_eq!(fake.calls.get().project, 2);
    }

    /// (b): a use outside every edited group composes differently.
    #[test]
    fn post_check_refuses_edit_changing_other_use() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (_, mut second, group) = go_pinned();
        recompose(&mut second, 1, "alpine:9.99");
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, merged(vec![group], Vec::new()));
        assert_blocked(&out.routed[0]);
        assert_eq!(out.routed[0].plan.status, Status::Unresolved);
    }

    /// (a): the edited group's use does not compose to its planned text
    /// (the splice wrote another digest than the plan).
    #[test]
    fn post_check_refuses_wrong_planned_text() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (_, mut second, mut group) = go_pinned();
        let wrong = format!("golang:1.22@{}", fake_digest("other"));
        recompose(&mut second, 0, &wrong);
        group.splices[0].1.text = format!("@{}", fake_digest("other"));
        let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
        let first = first_of(&fake, &files);
        let out = run(&fake, &files, &first, merged(vec![group], Vec::new()));
        assert_blocked(&out.routed[0]);
    }

    /// (b): a use missing from the second model, and a second-model use
    /// with no first-model counterpart, are changed uses.
    #[test]
    fn post_check_missing_or_new_use_is_changed() {
        let files = MemFiles::new().run("ci.yml", CI);
        let (edited, mut missing, group) = go_pinned();
        missing.uses.truncate(1);
        let (_, mut new, _) = go_pinned();
        let mut extra = new.uses[1].clone();
        extra.at = Model::over(&edited).site("ci.yml", "alpine:3.20");
        new.uses.push(extra);
        for second in [missing, new] {
            let fake = FakeModel::new(vec![two_uses(&files, "golang:1.22", "alpine:3.20"), second]);
            let first = first_of(&fake, &files);
            let out = run(
                &fake,
                &files,
                &first,
                merged(vec![group.clone()], Vec::new()),
            );
            assert_blocked(&out.routed[0]);
        }
    }

    /// §K R3: the post-check's walks are linear in the uses.
    #[test]
    fn post_check_budget() {
        let n = 200;
        let mut text = String::from("variables:\n");
        text.extend((0..n).map(|k| format!("  V{k}: img{k}:1.0\n")));
        text.extend((0..n).map(|k| format!("j{k}:\n  image: $V{k}\n")));
        let model = |files: &MemFiles, first: &str| {
            let mut m = Model::over(files);
            def_use(&mut m, "ci.yml", "V0", first, "$V0\n");
            for k in 1..n {
                def_use(
                    &mut m,
                    "ci.yml",
                    &format!("V{k}"),
                    &format!("img{k}:1.0"),
                    &format!("$V{k}\n"),
                );
            }
            m.build()
        };
        let files = MemFiles::new().run("ci.yml", &text);
        let (written, s) = pinned(&text, "img0:1.0");
        let edited = MemFiles::new().run("ci.yml", &written);
        let pinned0 = format!("img0:1.0@{}", fake_digest("img0:1.0"));
        let fake = FakeModel::new(vec![model(&files, "img0:1.0"), model(&edited, &pinned0)]);
        let first = first_of(&fake, &files);
        let m = merged(
            vec![routed(0, pin_plan("img0:1.0"), vec![(FileId(0), s)])],
            Vec::new(),
        );
        super::super::steps::budget(4 * n);
        let out = run(&fake, &files, &first, m.clone());
        super::super::steps::budget(usize::MAX);
        assert_eq!(out, m);
    }
}
