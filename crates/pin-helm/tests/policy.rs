//! The helm plugin under the pinning policy (M-C.T12; P §8.5, D205, D208).

mod common;

use std::sync::Arc;

use common::*;
use pin_core::policy::{BaseSettings, Policy, Rule, Settings, Style, Trust, What};
use pin_core::report::Status;
use pin_core::run::UpdatePolicy;

/// `what = helm:values-image`, `style = off`.
fn values_off() -> Policy {
    let rule = Rule {
        what: Some(What::parse("helm:values-image").unwrap()),
        where_: None,
        whose: None,
        set: Settings {
            style: Some(Style::Off),
            ..Settings::NONE
        },
        key: (0, 1, 1, 0),
        label: "pin.rules[0] in repo".into(),
    };
    let base = BaseSettings {
        style: Style::Digest,
        update: UpdatePolicy::for_tests(),
    };
    Policy::new(base, vec![rule], Arc::new(Trust::default()))
}

/// PT-C13 (helm): an off rule makes image strings and image maps `skipped`
/// with the rule's label; the registry is never asked.
#[tokio::test]
async fn values_off_rule_row() {
    let reg = Registry::start().await;
    let ctx = reg.ctx(UpdatePolicy::for_tests()).with_policy(values_off());
    let text = "image: nginx:1.25\nb:\n  image:\n    repository: nginx\n    tag: \"1.25\"\n";
    let found = reg.plan_with(&ctx, text, &selection()).await;
    assert_eq!(found.len(), 2, "{found:?}");
    for f in &found {
        assert_eq!(f.status, Status::Skipped, "{f:?}");
        assert_eq!(
            f.reason.as_deref(),
            Some("pinning off by pin.rules[0] in repo")
        );
        assert!(f.edits.is_empty() && f.new.is_none(), "{f:?}");
    }
    assert_eq!(reg.requests().await, 0);
}
