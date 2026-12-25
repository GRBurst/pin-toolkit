//! Reads of followed files: through the GitLab Files API (§F.4, D447,
//! D507), where only an [`Admitted`] value reaches a request, and from the
//! git objects of local copies (D653). One read per file and run.

#[cfg(feature = "local")]
use std::cell::{Cell, RefCell};
#[cfg(feature = "local")]
use std::collections::HashMap;
#[cfg(feature = "local")]
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(feature = "gitlab")]
use std::sync::PoisonError;

use super::{Ctx, FileKey};
use crate::follow::{Admitted, HINT_BIND, LocalCopy, Locate, NotRead, unread};
#[cfg(not(feature = "local"))]
use crate::git::read_at::Miss;
#[cfg(feature = "local")]
use crate::git::read_at::{self, Repo, Work};
use crate::git::read_at::{GitReadError, Located};

/// The read of `a`: host, project, ref as sent (`HEAD` for none), file
/// (§F.4); the follow phase's request slot (D504).
pub(super) fn file_key(a: &Admitted) -> FileKey {
    (
        a.host().to_string(),
        a.project().as_str().to_string(),
        a.git_ref().unwrap_or("HEAD").to_string(),
        a.file().to_string(),
    )
}

/// `text`, why a file is unreadable, says that a read without a credential was
/// refused (401, 403, 404): it ends in the hint to bind one (D453; r4 L3).
pub(crate) fn unbound_refusal(text: &str) -> bool {
    text.split_once("; ")
        .and_then(|(_, hint)| hint.strip_prefix(HINT_BIND))
        .is_some_and(|path| path.starts_with(' '))
}

impl Ctx {
    /// The text of the admitted file, or why it is not read; one read per
    /// `(host, project, ref as sent, file)` and run (§F.4).
    #[cfg(feature = "gitlab")]
    pub(crate) async fn gitlab_file(&self, a: &Admitted) -> Result<Arc<str>, NotRead> {
        let slot = {
            let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(files.entry(file_key(a)).or_default())
        };
        slot.get_or_init(|| self.read_file(a)).await.clone()
    }

    /// One Files API read with the credential bound to the host only
    /// (D31, D37, D45; compared in `host_key` form, D547); 401/403/404
    /// carry the D453 hint.
    #[cfg(feature = "gitlab")]
    async fn read_file(&self, a: &Admitted) -> Result<Arc<str>, NotRead> {
        use super::{DEFAULT_GLOBAL_CONFIG, GitlabAuth};
        use crate::follow::{HINT_JOB_TOKEN, MOVED, NOT_UTF8, TOO_LARGE};
        use crate::gitlab::{GitLabClient, files_api::FileRead};
        let g = &self.env.gitlab;
        let auth = g.auth_for_key(a.host());
        let hint = match &auth {
            GitlabAuth::Anonymous => {
                let path = g.global_config.as_deref().unwrap_or(DEFAULT_GLOBAL_CONFIG);
                format!("; {HINT_BIND} {path}")
            }
            GitlabAuth::Job(_) => format!("; {HINT_JOB_TOKEN}"),
            GitlabAuth::Private(_) => String::new(),
        };
        let (token, job) = auth.into_parts();
        let client = self
            .tls()
            .and_then(|tls| GitLabClient::remote_read(self.gitlab_base(a.host()), token, job, tls));
        let read = match client {
            Ok(c) => {
                let c = c
                    .with_net(self.env.net.clone())
                    .with_limits(self.env.limits);
                c.file_raw(a.project(), a.file(), a.git_ref()).await
            }
            Err(e) => {
                let text = crate::term::escape(&e).into_owned();
                FileRead::Failed {
                    class: text.clone(),
                    text,
                }
            }
        };
        let unreadable = |t: String| Err(NotRead::Unreadable(t));
        match read {
            FileRead::Text(t) => Ok(t.into()),
            FileRead::Moved => Err(NotRead::Note(MOVED.into())),
            FileRead::Status(c @ (401 | 403 | 404)) => unreadable(format!("HTTP {c}{hint}")),
            FileRead::Status(c) => unreadable(format!("HTTP {c}")),
            FileRead::TooLarge => unreadable(TOO_LARGE.into()),
            FileRead::NotUtf8 => unreadable(NOT_UTF8.into()),
            FileRead::Failed { text, class } => Err(NotRead::Transport { text, class }),
        }
    }

    /// Without the `gitlab` feature nothing is read.
    #[cfg(not(feature = "gitlab"))]
    pub(crate) async fn gitlab_file(&self, _a: &Admitted) -> Result<Arc<str>, NotRead> {
        let why = "api-includes: not built without the gitlab-ci plugin";
        Err(NotRead::Unreadable(why.into()))
    }

    /// The text of the file that [`Locate::locate`] found in `c`, or why it
    /// is not read.
    #[cfg(feature = "local")]
    pub(crate) fn local_file(&self, c: &LocalCopy, l: &Located) -> Result<Arc<str>, NotRead> {
        let key = (c.dir.clone(), l.blob.clone());
        let mut texts = self.local.texts.borrow_mut();
        let text = texts.entry(key).or_insert_with(|| {
            #[cfg(test)]
            self.local.reads.set(self.local.reads.get() + 1);
            let mut work = self.local.work.get();
            let read = |repo: &Repo| read_at::blob_within(repo, l, &mut work);
            let text = self.local.with(&c.dir, read);
            self.local.work.set(work);
            text.map_err(unread)
        });
        text.clone()
    }

    /// Without the `local` feature nothing is found, so nothing is read.
    #[cfg(not(feature = "local"))]
    pub(crate) fn local_file(&self, _c: &LocalCopy, _l: &Located) -> Result<Arc<str>, NotRead> {
        Err(unread(GitReadError::NotFound(Miss::NoCheckout)))
    }
}

/// A question to a folder and its answer.
#[cfg(feature = "local")]
type Answers<Q, T, E> = RefCell<HashMap<(PathBuf, Q), Result<T, E>>>;

/// What the run read from local copies, by their canonical folder (D653):
/// each question to a checkout is asked once, so a run has one answer
/// whatever changes meanwhile (VD43).
#[cfg(feature = "local")]
#[derive(Default)]
pub(super) struct LocalReads {
    repos: RefCell<HashMap<PathBuf, Result<Repo, GitReadError>>>,
    /// By ref as written and file.
    located: Answers<(Option<String>, String), Located, GitReadError>,
    /// By blob id.
    texts: Answers<String, Arc<str>, NotRead>,
    /// What the lookups and reads in all of them took (D697, D700).
    work: Cell<Work>,
    /// The blobs read, for the tests of what is not read (D676).
    #[cfg(test)]
    pub(super) reads: Cell<usize>,
}

#[cfg(feature = "local")]
impl LocalReads {
    /// `read` of the repository at `dir`, opened on first use.
    fn with<T>(
        &self,
        dir: &Path,
        read: impl FnOnce(&Repo) -> Result<T, GitReadError>,
    ) -> Result<T, GitReadError> {
        let mut repos = self.repos.borrow_mut();
        let repo = repos
            .entry(dir.to_path_buf())
            .or_insert_with(|| read_at::open(dir));
        repo.as_ref().map_err(|e| *e).and_then(read)
    }
}

impl Locate for Ctx {
    #[cfg(feature = "local")]
    fn locate(
        &self,
        c: &LocalCopy,
        git_ref: Option<&str>,
        file: &str,
    ) -> Result<Located, GitReadError> {
        let key = (c.dir.clone(), (git_ref.map(Into::into), file.into()));
        let mut located = self.local.located.borrow_mut();
        let found = located.entry(key).or_insert_with(|| {
            let mut work = self.local.work.get();
            let locate = |repo: &Repo| read_at::locate_within(repo, git_ref, file, &mut work);
            let found = self.local.with(&c.dir, locate);
            self.local.work.set(work);
            found
        });
        found.clone()
    }

    /// Without the `local` feature no checkout is looked at.
    #[cfg(not(feature = "local"))]
    fn locate(&self, _: &LocalCopy, _: Option<&str>, _: &str) -> Result<Located, GitReadError> {
        Err(GitReadError::NotFound(Miss::NoCheckout))
    }
}

#[cfg(all(test, feature = "gitlab", feature = "test-support"))]
mod tests {
    use std::collections::BTreeSet;

    use wiremock::matchers::any;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::follow::{External, HINT_JOB_TOKEN, MOVED, NOT_UTF8, TOO_LARGE, admit};
    use crate::plugin::ProjectEnv;
    use crate::run::{GitlabEnv, ResolverEnv, UpdatePolicy};

    const PRIMARY: &str = "gitlab.example.com";
    const OTHER: &str = "other.example.com";
    const CI: &str = "ci.example.com";
    const CONFIG: &str = "/xdg/pin-toolkit/config.toml";

    /// `file` of `acme/app` at `git_ref` on `host`, through `admit`.
    fn at(host: &str, git_ref: Option<&str>, file: &str) -> Admitted {
        let mut env = ProjectEnv {
            gitlab_primary: PRIMARY.into(),
            gitlab_hosts: vec![OTHER.into(), CI.into()],
            api_includes: true,
            ..ProjectEnv::default()
        };
        for h in [PRIMARY, OTHER, CI] {
            env.remote_reads.hosts.insert(h.into(), None);
        }
        let e = External::Project {
            host: host.into(),
            project: "acme/app".into(),
            git_ref: git_ref.map(Into::into),
            file: file.into(),
        };
        admit(&env, &e).expect("admitted")
    }

    fn file(host: &str) -> Admitted {
        at(host, None, "ci.yml")
    }

    /// One server per host, each answering every request with `resp`.
    async fn servers(resp: ResponseTemplate) -> [MockServer; 3] {
        let s = [
            MockServer::start().await,
            MockServer::start().await,
            MockServer::start().await,
        ];
        for server in &s {
            Mock::given(any())
                .respond_with(resp.clone())
                .mount(server)
                .await;
        }
        s
    }

    fn ctx(s: &[MockServer; 3], creds: impl FnOnce(&mut GitlabEnv)) -> Ctx {
        let mut env = ResolverEnv::default();
        env.gitlab.primary = PRIMARY.into();
        env.gitlab.hosts = BTreeSet::from([OTHER.into(), CI.into()]);
        env.gitlab.global_config = Some(CONFIG.into());
        for (h, server) in [PRIMARY, OTHER, CI].into_iter().zip(s) {
            env.base_urls.gitlab.insert(h.into(), server.uri());
        }
        creds(&mut env.gitlab);
        Ctx::new(UpdatePolicy::for_tests(), 0, env)
    }

    fn ok() -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_string("a: 1\n")
    }

    /// `(PRIVATE-TOKEN, JOB-TOKEN)` of every request `server` received.
    async fn tokens(server: &MockServer) -> Vec<(Option<String>, Option<String>)> {
        let h = |r: &wiremock::Request, n: &str| {
            r.headers
                .get(n)
                .map(|v| v.to_str().expect("ascii").to_string())
        };
        let reqs = server.received_requests().await.expect("recorded");
        reqs.iter()
            .map(|r| (h(r, "PRIVATE-TOKEN"), h(r, "JOB-TOKEN")))
            .collect()
    }

    fn private(t: &str) -> (Option<String>, Option<String>) {
        (Some(t.into()), None)
    }

    const NONE: (Option<String>, Option<String>) = (None, None);

    #[tokio::test]
    async fn gitlab_file_memo_one_request() {
        let s = servers(ok()).await;
        let ctx = ctx(&s, |_| {});
        let a = file(PRIMARY);
        let (x, y) = tokio::join!(ctx.gitlab_file(&a), ctx.gitlab_file(&a));
        assert_eq!(x.as_deref(), Ok("a: 1\n"));
        assert_eq!(y.as_deref(), Ok("a: 1\n"));
        assert_eq!(ctx.gitlab_file(&a).await.as_deref(), Ok("a: 1\n"));
        // `None` is sent as `HEAD`: the same read.
        let head = at(PRIMARY, Some("HEAD"), "ci.yml");
        assert_eq!(ctx.gitlab_file(&head).await.as_deref(), Ok("a: 1\n"));
        assert_eq!(tokens(&s[0]).await.len(), 1);
        let other = at(PRIMARY, Some("v1"), "ci.yml");
        assert_eq!(ctx.gitlab_file(&other).await.as_deref(), Ok("a: 1\n"));
        assert_eq!(tokens(&s[0]).await.len(), 2);
    }

    #[tokio::test]
    async fn gitlab_file_anonymous_without_binding() {
        let s = servers(ok()).await;
        let ctx = ctx(&s, |g| {
            g.gitlab_token = Some("pt".into());
            g.ci_job_token = Some("jt".into());
            g.ci_server_host = Some(CI.into());
        });
        assert!(ctx.gitlab_file(&file(OTHER)).await.is_ok());
        assert_eq!(tokens(&s[1]).await, vec![NONE]);
    }

    #[tokio::test]
    async fn gitlab_file_token_only_for_bound_host() {
        let s = servers(ok()).await;
        let ctx = ctx(&s, |g| {
            g.gitlab_token = Some("pt".into());
            g.bound.insert(OTHER.into(), "bt".into());
        });
        for h in [PRIMARY, OTHER, CI] {
            assert!(ctx.gitlab_file(&file(h)).await.is_ok(), "{h}");
        }
        assert_eq!(tokens(&s[0]).await, vec![private("pt")]);
        assert_eq!(tokens(&s[1]).await, vec![private("bt")]);
        assert_eq!(tokens(&s[2]).await, vec![NONE]);
    }

    /// T30a (security L1, D547): a primary, `CI_SERVER_HOST` or binding
    /// written with `:443` is the host the read goes to (`host_key` form):
    /// its token is sent, no anonymous read with a false hint.
    #[tokio::test]
    async fn gitlab_file_token_for_443_forms() {
        let s = servers(ok()).await;
        let ctx = ctx(&s, |g| {
            g.primary = format!("{PRIMARY}:443");
            g.gitlab_token = Some("pt".into());
            g.bound.insert(format!("{OTHER}:443"), "bt".into());
            g.ci_server_host = Some(format!("{CI}:443"));
            g.ci_job_token = Some("jt".into());
        });
        for h in [PRIMARY, OTHER, CI] {
            assert!(ctx.gitlab_file(&file(h)).await.is_ok(), "{h}");
        }
        assert_eq!(tokens(&s[0]).await, vec![private("pt")]);
        assert_eq!(tokens(&s[1]).await, vec![private("bt")]);
        assert_eq!(tokens(&s[2]).await, vec![(None, Some("jt".into()))]);
    }

    #[tokio::test]
    async fn gitlab_file_hint_unbound_404() {
        for code in [401, 403, 404] {
            let s = servers(ResponseTemplate::new(code)).await;
            let ctx = ctx(&s, |g| {
                g.bound.insert(OTHER.into(), "bt".into());
            });
            assert_eq!(
                ctx.gitlab_file(&file(CI)).await,
                Err(NotRead::Unreadable(format!(
                    "HTTP {code}; bind it in {CONFIG}"
                )))
            );
            assert_eq!(
                ctx.gitlab_file(&file(OTHER)).await,
                Err(NotRead::Unreadable(format!("HTTP {code}")))
            );
        }
        let s = servers(ResponseTemplate::new(500)).await;
        assert_eq!(
            ctx(&s, |_| {}).gitlab_file(&file(CI)).await,
            Err(NotRead::Unreadable("HTTP 500".into()))
        );
    }

    #[tokio::test]
    async fn gitlab_file_job_token_hint() {
        let s = servers(ResponseTemplate::new(404)).await;
        let ctx = ctx(&s, |g| {
            g.ci_job_token = Some("jt".into());
            g.ci_server_host = Some(CI.into());
        });
        assert_eq!(
            ctx.gitlab_file(&file(CI)).await,
            Err(NotRead::Unreadable(format!("HTTP 404; {HINT_JOB_TOKEN}")))
        );
    }

    /// Property (D674, r4 L3): over statuses and credentials, a refusal is
    /// told from its text exactly when no credential was sent.
    #[tokio::test]
    async fn unbound_refusal_iff_hint() {
        for code in [400, 401, 403, 404, 409, 500] {
            let s = servers(ResponseTemplate::new(code)).await;
            for cred in ["none", "private", "job"] {
                let ctx = ctx(&s, |g| match cred {
                    "private" => drop(g.bound.insert(CI.into(), "bt".into())),
                    "job" => {
                        g.ci_job_token = Some("jt".into());
                        g.ci_server_host = Some(CI.into());
                    }
                    _ => {}
                });
                let Err(NotRead::Unreadable(text)) = ctx.gitlab_file(&file(CI)).await else {
                    panic!("{code} {cred}");
                };
                let want = matches!(code, 401 | 403 | 404) && cred == "none";
                assert_eq!(unbound_refusal(&text), want, "{cred}: {text}");
            }
        }
        for text in [TOO_LARGE, NOT_UTF8, "", "bind it in", "x; y"] {
            assert!(!unbound_refusal(text), "{text}");
        }
    }

    #[tokio::test]
    async fn gitlab_file_moved_is_note() {
        let moved = ResponseTemplate::new(301).insert_header("Location", "/projects/123");
        let s = servers(moved).await;
        let ctx = ctx(&s, |_| {});
        assert_eq!(
            ctx.gitlab_file(&file(PRIMARY)).await,
            Err(NotRead::Note(MOVED.into()))
        );
        assert_eq!(tokens(&s[0]).await.len(), 1);
    }

    #[tokio::test]
    async fn gitlab_file_outcome_texts() {
        let big = ResponseTemplate::new(200).set_body_string("a".repeat((1 << 20) + 1));
        let s = servers(big).await;
        assert_eq!(
            ctx(&s, |_| {}).gitlab_file(&file(PRIMARY)).await,
            Err(NotRead::Unreadable(TOO_LARGE.into()))
        );
        let bytes = ResponseTemplate::new(200).set_body_bytes(vec![0xff]);
        let s = servers(bytes).await;
        assert_eq!(
            ctx(&s, |_| {}).gitlab_file(&file(PRIMARY)).await,
            Err(NotRead::Unreadable(NOT_UTF8.into()))
        );
    }

    #[tokio::test]
    async fn gitlab_file_job_token_only_ci_host() {
        let s = servers(ok()).await;
        let ctx = ctx(&s, |g| {
            g.ci_job_token = Some("jt".into());
            g.ci_server_host = Some(CI.into());
        });
        for h in [PRIMARY, OTHER, CI] {
            assert!(ctx.gitlab_file(&file(h)).await.is_ok(), "{h}");
        }
        assert_eq!(tokens(&s[0]).await, vec![NONE]);
        assert_eq!(tokens(&s[1]).await, vec![NONE]);
        assert_eq!(tokens(&s[2]).await, vec![(None, Some("jt".into()))]);
    }

    #[tokio::test]
    async fn gitlab_file_gitlab_token_only_primary() {
        let s = servers(ok()).await;
        let ctx = ctx(&s, |g| g.gitlab_token = Some("pt".into()));
        for h in [PRIMARY, OTHER, CI] {
            assert!(ctx.gitlab_file(&file(h)).await.is_ok(), "{h}");
        }
        assert_eq!(tokens(&s[0]).await, vec![private("pt")]);
        assert_eq!(tokens(&s[1]).await, vec![NONE]);
        assert_eq!(tokens(&s[2]).await, vec![NONE]);
    }

    #[tokio::test]
    async fn gitlab_file_memo_key_is_host_key() {
        let s = servers(ok()).await;
        let ctx = ctx(&s, |g| g.gitlab_token = Some("pt".into()));
        for h in [PRIMARY, "GitLab.Example.com:443", "GITLAB.EXAMPLE.COM"] {
            assert_eq!(ctx.gitlab_file(&file(h)).await.as_deref(), Ok("a: 1\n"));
        }
        assert_eq!(tokens(&s[0]).await, vec![private("pt")]);
    }
}

#[cfg(all(test, feature = "local", feature = "test-support", feature = "yaml"))]
mod local_tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;
    use crate::follow::{BAD_OBJECT, LocalKind, NOT_UTF8, TOO_LARGE};
    use crate::git::read_at::{BLOB_CAP, LOOKUP_CAP, Miss, Unusable, WORK_TIME};
    use crate::policy::ProjectPath;
    use crate::run::{ResolverEnv, UpdatePolicy};
    use crate::test_support::repo::Repo;

    const NO_REF: GitReadError = GitReadError::NotFound(Miss::NoRef);
    const NO_FILE: GitReadError = GitReadError::NotFound(Miss::NoFile);

    /// A repository in a fresh scratch dir under `$CARGO_MANIFEST_DIR/.tmp/`.
    fn repo(tag: &str) -> Repo {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("ctx-local-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Repo::init(&dir)
    }

    fn cleanup(repos: &[&Repo]) {
        for r in repos {
            let _ = std::fs::remove_dir_all(r.root());
        }
    }

    fn copy(r: &Repo, kind: LocalKind) -> LocalCopy {
        LocalCopy {
            dir: r.root().into(),
            shown: "lib".into(),
            host: "gitlab.example.com".into(),
            project: ProjectPath::parse("teama/ci-lib").expect("path"),
            kind,
            foreign: false,
        }
    }

    /// A run's context.
    fn ctx() -> Ctx {
        Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default())
    }

    /// D653: a checkout is opened once per run, whichever copy names it: a
    /// config that makes it unusable is not seen later, nor one that makes it
    /// usable again.
    #[test]
    fn ctx_repo_opened_once() {
        let r = repo("once");
        r.tag("v1", &r.commit(&[("a.yml", "a: 1\n"), ("b.yml", "b: 1\n")]));
        let (run, group) = (copy(&r, LocalKind::Run), copy(&r, LocalKind::Group));
        let config = r.git_dir().join("config");
        let good = std::fs::read(&config).unwrap();
        let (first, second) = (ctx(), ctx());
        assert!(first.locate(&run, Some("v1"), "a.yml").is_ok());
        r.config("extensions.refStorage", "reftable");
        assert!(first.locate(&group, Some("v1"), "b.yml").is_ok());
        let reftable = Err(GitReadError::Unusable(Unusable::Reftable));
        assert_eq!(second.locate(&run, Some("v1"), "a.yml"), reftable);
        std::fs::write(&config, good).unwrap();
        assert_eq!(second.locate(&group, Some("v1"), "b.yml"), reftable);
        assert!(ctx().locate(&run, Some("v1"), "a.yml").is_ok());
        cleanup(&[&r]);
    }

    /// D653, VD43: one answer per folder, ref as written and file in a run,
    /// though a ref moves or appears meanwhile.
    #[test]
    fn ctx_locate_memo() {
        let (r, other) = (repo("memo"), repo("memo-other"));
        let [c1, c2] = ["a: 1\n", "a: 2\n"].map(|text| r.commit(&[("a.yml", text)]));
        let theirs = other.commit(&[("a.yml", "a: 3\n")]);
        r.tag("v1", &c1);
        other.tag("v1", &theirs);
        let ctx = ctx();
        let at = |r: &Repo, git_ref: Option<&str>, file: &str| {
            let found = ctx.locate(&copy(r, LocalKind::Run), git_ref, file);
            found.map(|l| (l.refname, l.commit))
        };
        let v1 = |commit: &str| Ok(("refs/tags/v1".to_owned(), commit.to_owned()));
        for _ in 0..2 {
            assert_eq!(at(&r, Some("v1"), "a.yml"), v1(&c1));
            assert_eq!(at(&r, Some("v1"), "b.yml"), Err(NO_FILE));
            assert_eq!(at(&r, None, "a.yml"), Err(NO_REF));
            assert_eq!(at(&other, Some("v1"), "a.yml"), v1(&theirs));
            // What the second round must not see.
            let c3 = r.commit(&[("b.yml", "")]);
            r.tag("v1", &c3);
            r.remote_ref("main", &c2);
            r.origin_head("refs/remotes/origin/main");
        }
        let sha = Ok((c2.clone(), c2.clone()));
        assert_eq!(at(&r, Some(&c2), "a.yml"), sha, "its own key");
        cleanup(&[&r, &other]);
    }

    /// D697: one [`LOOKUP_CAP`] for the lookups in all copies of a run, not
    /// asked twice for one answer; what was found before stays readable.
    #[test]
    fn ctx_lookups_bounded_per_run() {
        let (r, other) = (repo("work"), repo("work-other"));
        for r in [&r, &other] {
            r.tag("v1", &r.commit(&[("a.yml", "a: 1\n")]));
        }
        let ctx = ctx();
        let find = |r: &Repo, file: &str| ctx.locate(&copy(r, LocalKind::Run), Some("v1"), file);
        let found = find(&r, "a.yml").expect("found");
        let mut work = ctx.local.work.get();
        let one = work.bytes;
        assert!(one > 0);
        work.bytes = LOOKUP_CAP - 2 * one;
        ctx.local.work.set(work);
        assert_eq!(find(&r, "b.yml"), Err(NO_FILE));
        assert_eq!(find(&other, "b.yml"), Err(NO_FILE));
        let spent = Err(GitReadError::Unusable(Unusable::Spent));
        assert_eq!(find(&other, "c.yml"), spent);
        assert_eq!(find(&r, "c.yml"), spent);
        assert_eq!(find(&r, "a.yml"), Ok(found.clone()));
        let text = ctx.local_file(&copy(&r, LocalKind::Run), &found);
        assert_eq!(text, Ok("a: 1\n".into()));
        cleanup(&[&r, &other]);
    }

    /// D700: one [`WORK_TIME`] for the lookups and the reads in all copies of
    /// a run; a file found before it is up is not read after it, and says why.
    #[test]
    fn ctx_local_time_bounded_per_run() {
        let (r, other) = (repo("time"), repo("time-other"));
        for r in [&r, &other] {
            r.tag("v1", &r.commit(&[("a.yml", "a: 1\n"), ("b.yml", "b: 1\n")]));
        }
        let (ctx, c) = (ctx(), copy(&r, LocalKind::Run));
        let find = |c: &LocalCopy, file: &str| ctx.locate(c, Some("v1"), file);
        let time = || ctx.local.work.get().time;
        assert_eq!(
            (time(), ctx.local.work.get().limit),
            (Duration::ZERO, WORK_TIME)
        );
        let [a, b] = ["a.yml", "b.yml"].map(|file| find(&c, file).expect("found"));
        let found = time();
        assert!(found > Duration::ZERO);
        assert_eq!(ctx.local_file(&c, &a), Ok("a: 1\n".into()));
        assert!(time() > found);
        let mut work = ctx.local.work.get();
        work.limit = work.time;
        ctx.local.work.set(work);
        let spent = Err(GitReadError::Unusable(Unusable::Spent));
        assert_eq!(find(&copy(&other, LocalKind::Run), "a.yml"), spent);
        assert_eq!(find(&c, "c.yml"), spent);
        let why = "limit of 60 s for git folders per run reached";
        assert_eq!(WORK_TIME.as_secs(), 60);
        let unread = Err(NotRead::Unreadable(why.into()));
        assert_eq!(ctx.local_file(&c, &b), unread);
        // What was read stays.
        assert_eq!(find(&c, "a.yml"), Ok(a.clone()));
        assert_eq!(ctx.local_file(&c, &a), Ok("a: 1\n".into()));
        cleanup(&[&r, &other]);
    }

    /// `l`'s blob is `blob`; `local_file` reads nothing else of it.
    fn located(blob: &str) -> Located {
        Located {
            refname: "refs/tags/v1".into(),
            commit: "0".repeat(40),
            blob: blob.into(),
            size: 0,
        }
    }

    /// D645: what is found but not readable ends as on the API path; an
    /// object broken or gone since it was located, too.
    #[test]
    fn ctx_local_file_too_large() {
        let r = repo("outcomes");
        let large = r.blob("x".repeat(BLOB_CAP as usize + 1));
        let full = "x".repeat(BLOB_CAP as usize);
        let gone = r.blob("gone");
        r.remove_object(&gone);
        let (ctx, c) = (ctx(), copy(&r, LocalKind::Run));
        let unreadable = |why: &str| Err(NotRead::Unreadable(why.into()));
        for (blob, want) in [
            (large, unreadable(TOO_LARGE)),
            (r.blob(&full), Ok(full.into())),
            (r.blob([0xff]), unreadable(NOT_UTF8)),
            (gone, unreadable(BAD_OBJECT)),
        ] {
            assert_eq!(ctx.local_file(&c, &located(&blob)), want, "{blob}");
        }
        cleanup(&[&r]);
    }

    /// D653: one read per folder and blob in a run.
    #[test]
    fn ctx_local_file_memo() {
        let (r, other) = (repo("text"), repo("text-other"));
        let (a, b) = (r.blob("a: 1\n"), r.blob("b: 1\n"));
        let (ctx, c) = (ctx(), copy(&r, LocalKind::Run));
        let read = |c: &LocalCopy, blob: &str| ctx.local_file(c, &located(blob)).ok();
        assert_eq!(read(&c, &a), Some("a: 1\n".into()));
        r.remove_object(&a);
        assert_eq!(read(&c, &a), Some("a: 1\n".into()), "not read again");
        assert_eq!(read(&c, &b), Some("b: 1\n".into()));
        assert_eq!(read(&copy(&other, LocalKind::Run), &a), None);
        cleanup(&[&r, &other]);
    }
}
