//! Reads of followed files through the GitLab Files API (§F.4, D447,
//! D507): only an [`Admitted`] value reaches a request; one read per file
//! and run.

use std::sync::Arc;
#[cfg(feature = "gitlab")]
use std::sync::PoisonError;

use super::{Ctx, FileKey};
use crate::follow::{Admitted, NotRead};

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
        use crate::follow::{HINT_BIND, HINT_JOB_TOKEN, MOVED, NOT_UTF8, TOO_LARGE};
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
