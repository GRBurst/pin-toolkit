//! The follow phase (V §5.4, D450, D506; §F.5): before the model, the
//! external includes the plugin wants are admitted, read and added to the
//! pass's files as [`Followed`] files.

use std::collections::BTreeSet;

use tokio::sync::Semaphore;

use crate::files::Followed;
use crate::follow::{External, NotRead, S40_TAIL, Scope, admit};
use crate::plugin::{Plugin, ProjectEnv, ProjectFiles, join_all};
use crate::run::Ctx;

/// The pass's files plus every followed file the rounds read: round 0
/// walks the run files, each later round only the files the previous one
/// inserted (D506); a want's alternatives are tried in order (D459).
pub(super) async fn phase<'a, P: Plugin>(
    p: &P,
    ctx: &Ctx,
    env: &ProjectEnv,
    files: &'a dyn ProjectFiles,
    sem: &Semaphore,
) -> Followed<'a> {
    let mut f = Followed::new(files);
    let (mut decided, mut fresh) = (BTreeSet::new(), None::<Vec<_>>);
    if !env.follow {
        return f;
    }
    loop {
        let scope = fresh.as_deref().map_or(Scope::Run, Scope::Followed);
        let wants = p.externals(&f, env, scope).into_iter();
        let mut open: Vec<_> =
            (wants.filter(|w| decided.insert((w.label.clone(), w.alternatives.clone())))).collect();
        let mut next = Vec::new();
        for stage in 0.. {
            if open.is_empty() {
                break;
            }
            let mut batch = Vec::new();
            for w in std::mem::take(&mut open) {
                let Some(e) = w.alternatives.get(stage) else {
                    continue;
                };
                match admit(env, e) {
                    Ok(a) => batch.push((w, a)),
                    Err(why) => not_read(ctx, &mut f, &w.label, e, why),
                }
            }
            let reads = batch.iter().map(|(_, a)| async move {
                let _permit = sem.acquire().await.expect("semaphore is never closed");
                ctx.gitlab_file(a).await
            });
            let reads = join_all(reads.collect()).await;
            for ((w, _), r) in batch.into_iter().zip(reads) {
                let e = &w.alternatives[stage];
                match r.and_then(|t| p.external_ok(&t).map(|()| t).map_err(NotRead::Unreadable)) {
                    Ok(t) if f.external(e).is_none() => {
                        next.push(f.insert(e.clone(), &w.label, Ok(t)))
                    }
                    Ok(_) => {} // read under another label: walked once
                    // D459: a 404 tries the next alternative, nothing else does.
                    Err(NotRead::Unreadable(t))
                        if t.starts_with("HTTP 404") && stage + 1 < w.alternatives.len() =>
                    {
                        f.insert(e.clone(), &w.label, Err(format!("could not be read ({t})")));
                        open.push(w);
                    }
                    Err(why) => not_read(ctx, &mut f, &w.label, e, why),
                }
            }
        }
        if next.is_empty() {
            break;
        }
        fresh = Some(next);
    }
    f
}

/// Records why `e` (of include `label`) is not read; a `follow` warning
/// unless it is a note (D447).
fn not_read(ctx: &Ctx, f: &mut Followed<'_>, label: &str, e: &External, why: NotRead) {
    let (text, warn) = match why {
        NotRead::NotFollowed => return ctx.warn_follow_once(label, S40_TAIL),
        NotRead::Note(t) => (format!("is not read ({t})"), false),
        NotRead::Unreadable(t) => (format!("could not be read ({t})"), true),
    };
    if warn {
        ctx.warn_follow_once(label, &text);
    }
    f.insert(e.clone(), label, Err(text));
}

#[cfg(all(test, feature = "gitlab", feature = "test-support"))]
mod tests {
    use std::sync::Arc;

    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::diag::{Diagnostics, WarnClass};
    use crate::files::MemFiles;
    use crate::follow::{External, Refusal, S40_TAIL, Want};
    use crate::origin::FileId;
    use crate::run::pass::fake::FakeModel;
    use crate::run::{ResolverEnv, UpdatePolicy};

    const HOST: &str = "gitlab.example.com";
    const CONFIG: &str = "/xdg/pin-toolkit/config.toml";

    fn ext(file: &str) -> External {
        External::Project {
            host: HOST.into(),
            project: "a/b".into(),
            git_ref: None,
            file: file.into(),
        }
    }

    fn label(file: &str) -> String {
        format!("project:a/b:{file}")
    }

    /// A run-file want of `files` as alternatives, at offset `n`.
    fn want_of(label: &str, alternatives: Vec<External>, n: usize) -> Want {
        Want {
            label: label.into(),
            alternatives,
            in_followed_file: false,
            pos: (FileId(0), n),
        }
    }

    fn want(file: &str, n: usize) -> Want {
        want_of(&label(file), vec![ext(file)], n)
    }

    /// Switch on; `HOST` primary, allowed for any path.
    fn env() -> ProjectEnv {
        let mut env = ProjectEnv {
            gitlab_primary: HOST.into(),
            api_includes: true,
            ..ProjectEnv::default()
        };
        env.remote_reads.hosts.insert(HOST.into(), None);
        env
    }

    /// The Files API of `HOST`: `(file, status, body)` per file; any other
    /// file answers 404.
    async fn stub(files: &[(&str, u16, &str)]) -> MockServer {
        let server = MockServer::start().await;
        for (file, status, body) in files {
            let at = format!("/projects/a%2Fb/repository/files/{file}/raw");
            let resp = ResponseTemplate::new(*status).set_body_string(*body);
            Mock::given(path(at))
                .respond_with(resp)
                .mount(&server)
                .await;
        }
        server
    }

    fn ctx(server: &MockServer, diag: &Arc<Diagnostics>) -> Ctx {
        let mut env = ResolverEnv::default();
        env.gitlab.primary = HOST.into();
        env.gitlab.global_config = Some(CONFIG.into());
        env.base_urls.gitlab.insert(HOST.into(), server.uri());
        Ctx::new(UpdatePolicy::for_tests(), 0, env).with_diagnostics(Arc::clone(diag))
    }

    /// The files requested from `server`, in arrival order.
    async fn requested(server: &MockServer) -> Vec<String> {
        let reqs = server.received_requests().await.expect("recorded");
        let file = |p: &str| p.split('/').nth_back(1).unwrap_or_default().to_string();
        reqs.iter().map(|r| file(r.url.path())).collect()
    }

    /// The `follow` warnings.
    fn warnings(diag: &Diagnostics) -> Vec<String> {
        let all = diag.take().into_iter();
        let follow = all.filter(|d| d.class == WarnClass::Follow);
        follow.map(|d| d.message).collect()
    }

    /// The record of `e`: the text, or why it is not read.
    fn rec(f: &Followed<'_>, e: &External) -> Option<Result<String, String>> {
        let file = f.external(e)?;
        Some(
            file.text
                .as_ref()
                .map(|t| t.to_string())
                .map_err(Clone::clone),
        )
    }

    /// The phase of `fake` over one run file.
    async fn run<'a>(
        fake: &FakeModel,
        ctx: &Ctx,
        env: &ProjectEnv,
        files: &'a MemFiles,
    ) -> Followed<'a> {
        phase(fake, ctx, env, files, &Semaphore::new(4)).await
    }

    fn files() -> MemFiles {
        MemFiles::new().run(".gitlab-ci.yml", "include: x\n")
    }

    #[tokio::test]
    async fn phase_follow_off_asks_nothing() {
        let (server, diag) = (stub(&[("x.yml", 200, "a: 1\n")]).await, Arc::default());
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let env = ProjectEnv {
            follow: false,
            ..env()
        };
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env, &files).await;
        assert_eq!(f.count(), 0);
        assert!(
            fake.scopes.lock().unwrap().is_empty(),
            "externals not asked"
        );
        assert!(requested(&server).await.is_empty());
        assert!(warnings(&diag).is_empty());
    }

    #[tokio::test]
    async fn phase_rounds_until_no_new_want() {
        let server = stub(&[
            ("x.yml", 200, "include: y.yml\n"),
            ("y.yml", 200, "include: z.yml\n"),
            ("z.yml", 200, "a: 1\n"),
        ])
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await, ["x.yml", "y.yml", "z.yml"]);
        assert_eq!(rec(&f, &ext("z.yml")), Some(Ok("a: 1\n".into())));
        let id = |n| FileId(FileId::EXTERNAL_BASE + n);
        let scopes = fake.scopes.lock().unwrap().clone();
        let want = [
            None,
            Some(vec![id(0)]),
            Some(vec![id(1)]),
            Some(vec![id(2)]),
        ];
        assert_eq!(scopes, want);
        assert!(warnings(&diag).is_empty());
    }

    #[tokio::test]
    async fn phase_followed_scope_only_fresh_ids() {
        let server = stub(&[
            ("x.yml", 200, "include: z.yml\n"),
            ("y.yml", 200, "include: z.yml\ninclude: x.yml\n"),
            ("z.yml", 200, "include: x.yml\n"),
        ])
        .await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0), want("y.yml", 9)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        assert_eq!(f.count(), 3);
        let mut got = requested(&server).await;
        got.sort();
        assert_eq!(got, ["x.yml", "y.yml", "z.yml"]);
        let id = |n| FileId(FileId::EXTERNAL_BASE + n);
        let scopes = fake.scopes.lock().unwrap().clone();
        let want = [None, Some(vec![id(0), id(1)]), Some(vec![id(2)])];
        assert_eq!(scopes, want, "a followed file is walked once");
    }

    #[tokio::test]
    async fn phase_second_alternative_on_404() {
        let server = stub(&[("y.yml", 200, "a: 1\n")]).await;
        let diag = Arc::default();
        let w = want_of("local:x", vec![ext("x.yml"), ext("y.yml")], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = format!("could not be read (HTTP 404; bind it in {CONFIG})");
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why)));
        assert_eq!(rec(&f, &ext("y.yml")), Some(Ok("a: 1\n".into())));
        assert_eq!(requested(&server).await, ["x.yml", "y.yml"]);
        assert!(warnings(&diag).is_empty(), "the include was read");
    }

    #[tokio::test]
    async fn phase_no_fallback_on_403() {
        let server = stub(&[("x.yml", 403, ""), ("y.yml", 200, "a: 1\n")]).await;
        let diag = Arc::default();
        let w = want_of("local:x", vec![ext("x.yml"), ext("y.yml")], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = format!("could not be read (HTTP 403; bind it in {CONFIG})");
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.clone())));
        assert_eq!(rec(&f, &ext("y.yml")), None);
        assert_eq!(requested(&server).await, ["x.yml"]);
        assert_eq!(warnings(&diag), [format!("include local:x {why}")]);
    }

    #[tokio::test]
    async fn phase_warns_once_per_label_message() {
        let server = stub(&[("x.yml", 500, ""), ("y.yml", 500, "")]).await;
        let diag = Arc::default();
        let main = External::Project {
            host: HOST.into(),
            project: "a/b".into(),
            git_ref: Some("main".into()),
            file: "x.yml".into(),
        };
        let fake = FakeModel::new(vec![]).wants(vec![
            want_of("project:a/b:x.yml", vec![ext("x.yml")], 0),
            want_of("project:a/b:x.yml", vec![main], 5),
            want("y.yml", 9),
        ]);
        let (ctx, files) = (ctx(&server, &diag), files());
        run(&fake, &ctx, &env(), &files).await;
        assert_eq!(requested(&server).await.len(), 3);
        assert_eq!(
            warnings(&diag),
            [
                "include project:a/b:x.yml could not be read (HTTP 500)",
                "include project:a/b:y.yml could not be read (HTTP 500)",
            ]
        );
    }

    #[tokio::test]
    async fn phase_notes_not_warned() {
        let server = stub(&[("x.yml", 301, "")]).await;
        let diag = Arc::default();
        let bad = External::Project {
            host: HOST.into(),
            project: "a/../b".into(),
            git_ref: None,
            file: "y.yml".into(),
        };
        let fake = FakeModel::new(vec![]).wants(vec![
            want("x.yml", 0),
            want_of("project:a/../b:y.yml", vec![bad.clone()], 5),
        ]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let moved = "is not read (no local copy; project moved)".to_string();
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(moved)));
        let invalid = "is not read (no local copy; invalid project path)".to_string();
        assert_eq!(rec(&f, &bad), Some(Err(invalid)));
        let off = ProjectEnv {
            api_includes: false,
            ..env()
        };
        let f = run(&fake, &ctx, &off, &files).await;
        let note = "is not read (no local copy; api-includes = false)".to_string();
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(note)));
        assert_eq!(requested(&server).await, ["x.yml"]);
        assert!(warnings(&diag).is_empty());
    }

    #[tokio::test]
    async fn phase_not_followed_warns_s40_text() {
        let server = stub(&[]).await;
        let diag = Arc::default();
        let refused = External::Refused(Refusal::NotFollowed);
        let w = want_of("remote:https://h.example/x.yml", vec![refused.clone()], 0);
        let fake = FakeModel::new(vec![]).wants(vec![w]);
        let (ctx, files) = (ctx(&server, &diag), files());
        for env in [
            env(),
            ProjectEnv {
                api_includes: false,
                ..env()
            },
        ] {
            let f = run(&fake, &ctx, &env, &files).await;
            assert_eq!(f.count(), 0, "nothing recorded");
        }
        let text = format!("include remote:https://h.example/x.yml {S40_TAIL}");
        assert_eq!(
            text,
            "include remote:https://h.example/x.yml is not followed in this version; variable uses of this pipeline are skipped"
        );
        assert_eq!(warnings(&diag), [text]);
        assert!(requested(&server).await.is_empty());
    }

    #[tokio::test]
    async fn phase_external_ok_err_unreadable() {
        let server = stub(&[("x.yml", 200, "include: y.yml\n!bad\n")]).await;
        let diag = Arc::default();
        let fake = FakeModel::new(vec![]).wants(vec![want("x.yml", 0)]);
        let (ctx, files) = (ctx(&server, &diag), files());
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = "could not be read (fake: the file does not parse)".to_string();
        assert_eq!(rec(&f, &ext("x.yml")), Some(Err(why.clone())));
        assert_eq!(
            requested(&server).await,
            ["x.yml"],
            "its includes are not walked"
        );
        assert_eq!(
            warnings(&diag),
            [format!("include project:a/b:x.yml {why}")]
        );
        let unknown = External::Project {
            host: "evil.example".into(),
            project: "a/b".into(),
            git_ref: None,
            file: "x.yml".into(),
        };
        let fake =
            FakeModel::new(vec![]).wants(vec![want_of("project:evil", vec![unknown.clone()], 0)]);
        let f = run(&fake, &ctx, &env(), &files).await;
        let why = "could not be read (host not enabled: evil.example)".to_string();
        assert_eq!(rec(&f, &unknown), Some(Err(why.clone())));
        assert_eq!(warnings(&diag), [format!("include project:evil {why}")]);
    }
}
