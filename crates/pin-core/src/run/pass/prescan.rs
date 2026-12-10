//! Step 2b of the pass (V §5.4; D320, D404; VD60, VD72, L10): the own
//! registry path is asked only when a file the model reads names
//! `CI_REGISTRY_IMAGE` or `CI_REGISTRY` as a whole word. Lane F.

use crate::files::{names_registry_vars, names_registry_vars_in};
use crate::origin::FileId;
use crate::plugin::{ProjectEnv, ProjectFiles};
use crate::policy::anyway::AnywayCase;
use crate::run::Ctx;

/// The env the first model is built with (D320, VD60): with the own
/// registry path when a run file names the registry; no request otherwise.
pub(crate) async fn env(ctx: &Ctx, files: &dyn ProjectFiles, env: &ProjectEnv) -> ProjectEnv {
    let mut env = env.clone();
    env.unseen_include = ctx.policy().anyway_any(AnywayCase::UnseenInclude); // D610
    if names_registry_vars(files) {
        env.registry_image = Some(ctx.own_registry_path().await);
    }
    env
}

/// L10 (D404): the env to build the model again with, when `env` has no
/// registry path and a context file the model read names the registry.
/// Those files hold the ids after every plugin's run files (`file(id)` from
/// [`ProjectFiles::first_read`] until `None`; L3 of security review 2b: not
/// after this plugin's alone), then the followed files (D508).
pub(crate) async fn again(
    ctx: &Ctx,
    files: &dyn ProjectFiles,
    env: &ProjectEnv,
) -> Option<ProjectEnv> {
    if env.registry_image.is_some() {
        return None;
    }
    let read = (files.first_read().0..)
        .map(FileId)
        .take_while(|&id| files.file(id).is_some());
    // D508, VD60: the followed files come after them (any file of the pass).
    if !names_registry_vars_in(files, read.chain(files.followed_ids())) {
        return None;
    }
    let registry_image = Some(ctx.own_registry_path().await);
    Some(ProjectEnv {
        registry_image,
        ..env.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    use std::sync::Arc;

    use crate::files::{Followed, MemFiles, Overlay};
    use crate::follow::External;
    use crate::git::Remote;
    use crate::policy::OwnPathInputs;
    use crate::run::{ProjectSettings, ResolverEnv, TrustLine, UpdatePolicy};

    const PATH: &str = "registry.gitlab.com/group/app";

    /// A project on gitlab.com: its own path is known without a request,
    /// and the derivation records one trust line (the count of "fetches").
    fn ctx() -> Ctx {
        let own = OwnPathInputs {
            origin: Some(Remote {
                host: "gitlab.com".into(),
                port: None,
                path: "group/app".into(),
            }),
            ..OwnPathInputs::default()
        };
        let s = ProjectSettings {
            own,
            ..ProjectSettings::for_tests(UpdatePolicy::for_tests())
        };
        Ctx::for_run(s, 0, ResolverEnv::default())
    }

    /// D610: `unseen_include` is on when case E can enable some name (its
    /// key `true` or a regex), never otherwise.
    #[tokio::test]
    async fn env_unseen_include_follows_policy() {
        use crate::policy::anyway::{AnywayCase, AnywaySettings};
        use crate::policy::{BaseSettings, Policy, Style, Trust};
        let with = |case: Option<(AnywayCase, bool, &str)>| {
            let mut spec = [(false, ""); 5];
            if let Some((c, all, re)) = case {
                spec[c as usize] = (all, re);
            }
            let base = BaseSettings {
                style: Style::Digest,
                update: UpdatePolicy::for_tests(),
            };
            let policy = Policy::new(base, vec![], Arc::new(Trust::default()))
                .with_anyway(AnywaySettings::new(spec).unwrap());
            Ctx::new(UpdatePolicy::for_tests(), 0, ResolverEnv::default()).with_policy(policy)
        };
        let files = MemFiles::new().run("a.yml", "image: app:1\n");
        let e = AnywayCase::UnseenInclude;
        let cases = [
            (Some((e, true, "")), true),
            (Some((e, false, "X")), true),
            (None, false),
            (Some((AnywayCase::DifferentArtifacts, true, "")), false),
            (Some((AnywayCase::OtherReaders, false, "X")), false),
            (Some((AnywayCase::OutsideRun, true, "")), false),
            (Some((AnywayCase::FollowedDefinition, true, "")), false),
        ];
        for (case, want) in cases {
            let got = env(&with(case), &files, &ProjectEnv::default()).await;
            assert_eq!(got.unseen_include, want, "{case:?}");
        }
    }

    fn fetches(ctx: &Ctx) -> usize {
        let lines = ctx.take_trust_lines();
        assert!(lines.iter().all(|l| matches!(l, TrustLine::Known { .. })));
        lines.len()
    }

    /// D320, VD60: a run file naming the registry → the env carries the
    /// own path, asked once; the L10 check then asks nothing more.
    #[tokio::test]
    async fn run_file_naming_registry_fetches_once() {
        let ctx = ctx();
        let files = MemFiles::new().run("a.yml", "image: $CI_REGISTRY_IMAGE/app:1\n");
        let got = env(&ctx, &files, &ProjectEnv::default()).await;
        assert_eq!(got.registry_image, Some(Ok(PATH.to_string())));
        assert_eq!(again(&ctx, &files, &got).await, None);
        assert_eq!(fetches(&ctx), 1);
    }

    /// L10 (D404): only a context file the model read names the registry →
    /// `again` gives the env with the own path (the driver evaluates once
    /// more).
    #[tokio::test]
    async fn context_file_naming_registry_reevaluates() {
        let ctx = ctx();
        let files = MemFiles::new()
            .run("a.yml", "include: b.yml\n")
            .repo("b.yml", "x:\n  image: ${CI_REGISTRY}/group/app:1\n");
        let first = env(&ctx, &files, &ProjectEnv::default()).await;
        assert_eq!(first.registry_image, None);
        assert_eq!(fetches(&ctx), 0);
        let want = ProjectEnv {
            registry_image: Some(Ok(PATH.to_string())),
            ..first.clone()
        };
        assert_eq!(again(&ctx, &files, &first).await, Some(want));
        assert_eq!(fetches(&ctx), 1);
    }

    /// L3 (T35d, security review 2b): in a scoped overlay (checkpoint 2b M1)
    /// another plugin's run file is a context file, yet the model did not
    /// read it: naming the registry there asks nothing. A file the model
    /// read (after every run file) still does.
    #[tokio::test]
    async fn other_plugins_run_file_is_not_scanned() {
        let ctx = ctx();
        let other = "image: $CI_REGISTRY_IMAGE/app:1\n";
        let base = MemFiles::new()
            .run("a.yml", "include: c.yml\n")
            .run("b.yml", other);
        let own = BTreeSet::from([FileId(0)]);
        let files = Overlay::scoped(&base, &[], Some(&own));
        let first = env(&ctx, &files, &ProjectEnv::default()).await;
        assert_eq!(again(&ctx, &files, &first).await, None);
        assert_eq!(fetches(&ctx), 0);
        let base = base.repo("c.yml", other);
        let files = Overlay::scoped(&base, &[], Some(&own));
        assert!(again(&ctx, &files, &first).await.is_some());
        assert_eq!(fetches(&ctx), 1);
    }

    /// S67(d)'s plant: `CI_REGISTRY_USER` names no registry path (L6).
    #[tokio::test]
    async fn bare_substring_does_not_fetch() {
        let ctx = ctx();
        let files = MemFiles::new()
            .run("a.yml", "x:\n  script: echo $CI_REGISTRY_USER\n")
            .repo("b.yml", "y: $CI_REGISTRY_USER $MY_CI_REGISTRY\n");
        let got = env(&ctx, &files, &ProjectEnv::default()).await;
        assert_eq!(got, ProjectEnv::default());
        assert_eq!(again(&ctx, &files, &got).await, None);
        assert_eq!(fetches(&ctx), 0);
    }

    /// Guard: no name anywhere → no request, the env unchanged.
    #[tokio::test]
    async fn no_name_no_request() {
        let ctx = ctx();
        let files = MemFiles::new()
            .run("a.yml", "image: alpine:3\n")
            .repo("b.yml", "image: busybox\n");
        let given = ProjectEnv {
            units: Some(7),
            ..ProjectEnv::default()
        };
        assert_eq!(env(&ctx, &files, &given).await, given);
        assert_eq!(again(&ctx, &files, &given).await, None);
        assert_eq!(fetches(&ctx), 0);
    }

    /// VD60 over followed files (D508): a followed file (not a run file)
    /// naming the registry counts as "any file of the pass", so `again`
    /// asks for the own path once.
    #[tokio::test]
    async fn prescan_again_sees_followed_file() {
        let ctx = ctx();
        let base = MemFiles::new().run("a.yml", "include: lib.yml\n");
        let mut files = Followed::new(&base);
        files.insert(
            External::Project {
                host: "gitlab.com".into(),
                project: "a/b".into(),
                git_ref: None,
                file: "lib.yml".into(),
            },
            false,
            "project:a/b:lib.yml",
            Ok(Arc::from("image: $CI_REGISTRY_IMAGE/app:1\n")),
        );
        let first = env(&ctx, &files, &ProjectEnv::default()).await;
        assert_eq!(first.registry_image, None);
        let want = ProjectEnv {
            registry_image: Some(Ok(PATH.to_string())),
            ..first.clone()
        };
        assert_eq!(again(&ctx, &files, &first).await, Some(want));
        assert_eq!(fetches(&ctx), 1);
    }

    /// Guard (D508): followed files that name no registry leave `again`
    /// as it was for the run files: no request.
    #[tokio::test]
    async fn prescan_again_run_ids_unchanged() {
        let ctx = ctx();
        let base = MemFiles::new().run("a.yml", "image: alpine:3\n");
        let mut files = Followed::new(&base);
        files.insert(
            External::Project {
                host: "gitlab.com".into(),
                project: "a/b".into(),
                git_ref: None,
                file: "lib.yml".into(),
            },
            false,
            "project:a/b:lib.yml",
            Ok(Arc::from("image: busybox\n")),
        );
        let first = env(&ctx, &files, &ProjectEnv::default()).await;
        assert_eq!(again(&ctx, &files, &first).await, None);
        assert_eq!(fetches(&ctx), 0);
    }
}
