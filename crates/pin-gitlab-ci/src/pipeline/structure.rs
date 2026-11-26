//! Jobs, `extends`, `!reference` and `default:` (V §6.2; D304-D306, D315).
// D314 build-up allowance for test builds (as value.rs; T25 removes it).
#![cfg_attr(test, allow(dead_code))]

/// The top-level keys that are not jobs ([G4]; §F.7). Shared with `vars`
/// (D309 scope strings), so it lands before the lanes that use it.
pub(crate) const KEYWORDS: [&str; 11] = [
    "default",
    "include",
    "stages",
    "variables",
    "workflow",
    "image",
    "services",
    "cache",
    "before_script",
    "after_script",
    "spec",
];
