//! The remote-read gate (P §9.10, D244): which switches a repository's own
//! file widens, whether a personal entry or a remembered answer covers the
//! request, and the decision. Pure: no I/O, no environment, no terminal.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// One remote-read switch and the text the prompt shows for it.
#[derive(Debug, PartialEq, Eq)]
pub struct RemoteRead {
    pub name: &'static str,
    pub prompt: &'static str,
}

/// P §9.9's table, in its order. V1e-1/V1e-2/V1f append rows (and a
/// `SWITCH_FIELDS` row in the toolkit, and `remoteReadSwitches` in Nix).
pub const REMOTE_READ_SWITCHES: &[RemoteRead] = &[RemoteRead {
    name: crate::keys::name::OWN_PATH_API,
    prompt: "ask the GitLab projects API for this project's registry path",
}];

/// `repo-remote-reads.mode`: what a widening repository file gets when no
/// entry or remembered answer decides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GateMode {
    #[default]
    Allow,
    Ask,
    AskOnce,
    Deny,
}

impl GateMode {
    pub const NAMES: &'static [&'static str] = &["allow", "ask", "ask-once", "deny"];

    pub fn parse(s: &str) -> Option<Self> {
        [Self::Allow, Self::Ask, Self::AskOnce, Self::Deny]
            .into_iter()
            .find(|m| m.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            GateMode::Allow => "allow",
            GateMode::Ask => "ask",
            GateMode::AskOnce => "ask-once",
            GateMode::Deny => "deny",
        }
    }
}

/// The layer the mode came from (D250).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeSource {
    Default,
    Global,
    Env,
    Cli,
}

/// A project's identity (D259): its canonical root and its origin in
/// `host[:port]/path` form, `""` for a project without origin.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Identity {
    pub root: PathBuf,
    pub origin: String,
}

/// A declarative entry. `origin: None` = omitted (D272): any origin in a
/// deny entry, none in an allow entry. `reads`/`hosts` `None` = every.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub root: PathBuf,
    pub origin: Option<String>,
    pub reads: Option<Vec<String>>,
    pub hosts: Option<Vec<String>>,
}

/// A remembered answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Always,
    Never,
}

/// One entry of the state file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remembered {
    pub id: Identity,
    pub answer: Answer,
    pub reads: Vec<String>,
    pub hosts: Vec<String>,
    pub date: String,
}

/// What a project's file asks for: the widened switches W (table order)
/// and the hosts H they may contact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub reads: Vec<&'static str>,
    pub hosts: BTreeSet<String>,
}

/// The switches the repository's file widens: K is kept iff `v(K)` (the
/// fold with every layer) and not `v_minus(K)` (the fold without the
/// repository's file), in table order. Every switch of `switches` is gated
/// the same way (P8.1-5).
pub fn widened(
    switches: &[RemoteRead],
    v: impl Fn(&str) -> bool,
    v_minus: impl Fn(&str) -> bool,
) -> Vec<&RemoteRead> {
    switches
        .iter()
        .filter(|s| v(s.name) && !v_minus(s.name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test-only switch: gated by the same fold as the built ones.
    const TEST_SWITCH: RemoteRead = RemoteRead {
        name: "test-switch",
        prompt: "a test-only remote read",
    };

    fn table() -> Vec<RemoteRead> {
        REMOTE_READ_SWITCHES
            .iter()
            .map(|r| RemoteRead {
                name: r.name,
                prompt: r.prompt,
            })
            .chain([TEST_SWITCH])
            .collect()
    }

    /// PT-C26 (pure part), P8.1-5: only (v, v₋) = (true, false) widens,
    /// for every switch of the table, in table order.
    #[test]
    fn repo_gate_widening() {
        let table = table();
        assert!(table.len() >= 2);
        let pairs = [(false, false), (false, true), (true, false), (true, true)];
        // Every assignment of a (v, v₋) pair to each switch.
        let n = table.len() as u32;
        for code in 0..4usize.pow(n) {
            let pick = |name: &str| {
                let i = table.iter().position(|r| r.name == name).unwrap();
                pairs[code / 4usize.pow(i as u32) % 4]
            };
            let got: Vec<&str> = widened(&table, |k| pick(k).0, |k| pick(k).1)
                .into_iter()
                .map(|r| r.name)
                .collect();
            let want: Vec<&str> = table
                .iter()
                .map(|r| r.name)
                .filter(|k| pick(k) == (true, false))
                .collect();
            assert_eq!(got, want, "assignment {code}");
        }
        // The test-only switch alone is gated like the others.
        let only_test = widened(&table, |k| k == TEST_SWITCH.name, |_| false);
        assert_eq!(only_test, vec![&TEST_SWITCH]);
        // Every switch widened: table order.
        let all: Vec<&str> = widened(&table, |_| true, |_| false)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(all, vec![crate::keys::name::OWN_PATH_API, TEST_SWITCH.name]);
    }

    #[test]
    fn gate_mode_names() {
        for &n in GateMode::NAMES {
            let m = GateMode::parse(n).unwrap_or_else(|| panic!("{n} parses"));
            assert_eq!(m.as_str(), n);
        }
        assert_eq!(GateMode::parse("maybe"), None);
        assert_eq!(GateMode::default(), GateMode::Allow);
    }
}
