//! The `helm` plugin (spec §4 H2/H3): container images in Helm values files.

pub mod values;

use std::path::Path;

use pin_core::plugin::{Finding, KindSet, KindSpec, Plugin, PluginMeta, ScanError, Source};
use pin_core::report::{Notice, Status};
use pin_core::run::Ctx;

use crate::values::{ValuesTarget, discover};

/// Kind id of the images in values files.
pub const VALUES_IMAGE: &str = "values-image";

/// The kinds this plugin finds.
pub const KINDS: [KindSpec; 1] = [KindSpec {
    id: VALUES_IMAGE,
    default_on: true,
    help: "image references in Helm values files: image strings (H2) and image maps (H3)",
}];

/// Files the plugin claims by default (globs, D134).
pub const DEFAULT_FILES: [&str; 4] = [
    "**/values.yaml",
    "**/values.yml",
    "**/values[-.]*.yaml",
    "**/values[-.]*.yml",
];

/// The helm plugin: images in `values*.yaml`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Helm;

impl PluginMeta for Helm {
    fn id(&self) -> &'static str {
        "helm"
    }

    fn kinds(&self) -> &'static [KindSpec] {
        &KINDS
    }

    fn default_files(&self) -> &'static [&'static str] {
        &DEFAULT_FILES
    }
}

impl Plugin for Helm {
    type Target = ValuesTarget;

    /// `discover` with the O2 default (`tag_digest` on), when `values-image`
    /// is on. `Err` = the file is not valid YAML (§6.9).
    fn scan(&self, _path: &Path, text: &str, on: &KindSet) -> Result<Vec<ValuesTarget>, ScanError> {
        if on.contains(VALUES_IMAGE) {
            discover(text, true)
        } else {
            Ok(Vec::new())
        }
    }

    async fn resolve(&self, _ctx: &Ctx, _src: &Source<'_>, _t: &ValuesTarget) -> Finding {
        Finding {
            line: 0,
            kind: VALUES_IMAGE,
            reference: String::new(),
            old: String::new(),
            new: None,
            status: Status::Skipped,
            reason: Some("todo".to_string()),
            edits: Vec::new(),
            follow_up: None,
            notice: Notice::Plain,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};

    /// D132/D133: one kind, on by default; the help names both forms.
    #[test]
    fn meta() {
        assert_eq!(Helm.id(), "helm");
        let ids: Vec<_> = Helm.kinds().iter().map(|k| k.id).collect();
        assert_eq!(ids, ["values-image"]);
        assert!(Helm.kinds()[0].default_on);
        let help = Helm.kinds()[0].help;
        assert!(help.contains("H2") && help.contains("H3"), "{help}");
        assert_eq!(Helm.default_files(), DEFAULT_FILES);
    }

    /// `scan` is `discover` for the enabled kind only.
    #[test]
    fn scan_is_discover_filtered_by_kind() {
        let text = "image: nginx:1.25\n";
        let on = KindSet::defaults(&KINDS);
        let found = Helm.scan(Path::new("values.yaml"), text, &on).unwrap();
        assert_eq!(found, discover(text, true).unwrap());
        assert_eq!(found.len(), 1);
        let mut off = on;
        off.set(VALUES_IMAGE, false);
        assert_eq!(Helm.scan(Path::new("values.yaml"), text, &off), Ok(vec![]));
        assert!(
            Helm.scan(
                Path::new("values.yaml"),
                "a: [\n",
                &KindSet::defaults(&KINDS)
            )
            .is_err()
        );
    }

    /// The globs as pin-toolkit builds them (`literal_separator(true)`).
    fn default_set() -> GlobSet {
        let mut b = GlobSetBuilder::new();
        for g in DEFAULT_FILES {
            let glob: Glob = GlobBuilder::new(g).literal_separator(true).build().unwrap();
            b.add(glob);
        }
        b.build().unwrap()
    }

    /// D134: values files at any depth; nothing else.
    #[test]
    fn default_files_glob_table() {
        let set = default_set();
        for yes in [
            "values.yaml",
            "values.yml",
            "charts/app/values.yaml",
            "deploy/values-prod.yaml",
            "values.prod.yml",
        ] {
            assert!(set.is_match(yes), "{yes} must match");
        }
        for no in [
            "Chart.yaml",
            "myvalues.yaml",
            "values_x.yaml",
            "values.yaml.gotmpl",
            "values/x.yaml",
            "values.json",
            "helmfile.yaml",
            "templates/deployment.yaml",
        ] {
            assert!(!set.is_match(no), "{no} must not match");
        }
    }
}
