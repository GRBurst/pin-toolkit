//! The project model of this plugin (V §5.3): facts and inputs from the
//! `ProjectEnv`, one parse per use, and the claim join with the per-file
//! targets.

use pin_core::plugin::{ProjectEnv, Selection};

use crate::pipeline::Inputs;
use crate::predefined::{self, Facts};

/// The GitLab facts of the project (D319, D339): field by field, the hosts in
/// config order.
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d1.T39a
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
#[cfg_attr(not(test), allow(dead_code))] // build-up: V1d1.T39a
pub(crate) fn inputs_of(env: &ProjectEnv, sel: &Selection) -> Inputs {
    Inputs {
        image_paths: sel.image_paths.clone(),
        ..Inputs::new(predefined::computed(&facts_of(env)))
    }
}

#[cfg(test)]
mod tests {
    use pin_core::plugin::{KindSet, Selection};

    use super::*;
    use crate::KINDS;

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
