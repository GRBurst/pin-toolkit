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

/// Whether an entry names this identity (D272): the same root and the same
/// origin; an omitted origin matches any origin in a deny entry and only a
/// project without origin in an allow entry (fail closed both ways).
pub fn entry_matches(e: &Entry, id: &Identity, deny: bool) -> bool {
    e.root == id.root
        && match &e.origin {
            Some(o) => *o == id.origin,
            None => deny || id.origin.is_empty(),
        }
}

/// Every item of `want` is in `have`; `None` (omitted) has every item.
fn subset<'a>(mut want: impl Iterator<Item = &'a str>, have: Option<&[String]>) -> bool {
    have.is_none_or(|have| want.all(|w| have.iter().any(|h| h == w)))
}

/// Some item of `want` is in `have`; `None` (omitted) has every item.
fn meets<'a>(mut want: impl Iterator<Item = &'a str>, have: Option<&[String]>) -> bool {
    have.is_none_or(|have| want.any(|w| have.iter().any(|h| h == w)))
}

/// An allow entry covers a request when it names the identity and lists
/// every widened switch and every host (an omitted list means every).
pub fn allow_covers(e: &Entry, id: &Identity, r: &Request) -> bool {
    entry_matches(e, id, false)
        && subset(r.reads.iter().copied(), e.reads.as_deref())
        && subset(r.hosts.iter().map(String::as_str), e.hosts.as_deref())
}

/// A deny entry covers a request when it names the identity and shares a
/// switch and a host with it (an omitted list means every).
pub fn deny_covers(e: &Entry, id: &Identity, r: &Request) -> bool {
    entry_matches(e, id, true)
        && meets(r.reads.iter().copied(), e.reads.as_deref())
        && meets(r.hosts.iter().map(String::as_str), e.hosts.as_deref())
}

/// A remembered `always` covers a request of the same identity that it
/// lists entirely (the allow rule on its lists): a grown request is asked
/// again.
pub fn always_covers(m: &Remembered, id: &Identity, r: &Request) -> bool {
    m.answer == Answer::Always
        && m.id == *id
        && subset(r.reads.iter().copied(), Some(&m.reads))
        && subset(r.hosts.iter().map(String::as_str), Some(&m.hosts))
}

/// A remembered `never` covers every request of the same identity.
pub fn never_covers(m: &Remembered, id: &Identity) -> bool {
    m.answer == Answer::Never && m.id == *id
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

    const NAMES: [&str; 3] = ["own-path-api", "test-switch", "third-read"];
    const HOSTS: [&str; 3] = ["h1.example", "h2.example", "h3.example:8443"];
    const ROOT: &str = "/home/u/app";
    const ORIGIN: &str = "gitlab.example.com/g/a";

    fn id(root: &str, origin: &str) -> Identity {
        Identity {
            root: root.into(),
            origin: origin.into(),
        }
    }

    /// Every subset of `of`, by bit mask.
    fn subsets(of: &[&'static str]) -> Vec<Vec<&'static str>> {
        (0..1usize << of.len())
            .map(|m| {
                (0..of.len())
                    .filter(|i| m >> i & 1 == 1)
                    .map(|i| of[i])
                    .collect()
            })
            .collect()
    }

    /// `None` (omitted) and every subset.
    fn lists(of: &[&'static str]) -> Vec<Option<Vec<String>>> {
        std::iter::once(None)
            .chain(
                subsets(of)
                    .into_iter()
                    .map(|s| Some(s.into_iter().map(String::from).collect())),
            )
            .collect()
    }

    fn request(w: &[&'static str], h: &[&'static str]) -> Request {
        Request {
            reads: w.to_vec(),
            hosts: h.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn entry(
        origin: Option<&str>,
        reads: Option<Vec<String>>,
        hosts: Option<Vec<String>>,
    ) -> Entry {
        Entry {
            root: ROOT.into(),
            origin: origin.map(String::from),
            reads,
            hosts,
        }
    }

    fn remembered(answer: Answer, i: &Identity, reads: &[String], hosts: &[String]) -> Remembered {
        Remembered {
            id: i.clone(),
            answer,
            reads: reads.to_vec(),
            hosts: hosts.to_vec(),
            date: "2026-11-21".into(),
        }
    }

    fn set(xs: &[&str]) -> BTreeSet<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    /// §13.3 P-cover: over 3 switches × 3 hosts and every list/request
    /// pair, allow and always cover ⇔ W ⊆ reads ∧ H ⊆ hosts; deny covers ⇔
    /// reads ∩ W ≠ ∅ ∧ hosts ∩ H ≠ ∅ (an omitted list means every).
    #[test]
    fn entry_covers() {
        let me = id(ROOT, ORIGIN);
        let (mut hits, mut misses) = (0, 0);
        for reads in lists(&NAMES) {
            for hosts in lists(&HOSTS) {
                let e = entry(Some(ORIGIN), reads.clone(), hosts.clone());
                for w in subsets(&NAMES) {
                    for h in subsets(&HOSTS) {
                        let r = request(&w, &h);
                        let (ws, hs) = (set(&w), set(&h));
                        let have = |l: &Option<Vec<String>>| {
                            l.as_ref()
                                .map(|v| v.iter().cloned().collect::<BTreeSet<_>>())
                        };
                        let (rs, hs_e) = (have(&reads), have(&hosts));
                        let allow = rs.as_ref().is_none_or(|s| ws.is_subset(s))
                            && hs_e.as_ref().is_none_or(|s| hs.is_subset(s));
                        let deny = rs.as_ref().is_none_or(|s| !s.is_disjoint(&ws))
                            && hs_e.as_ref().is_none_or(|s| !s.is_disjoint(&hs));
                        assert_eq!(allow_covers(&e, &me, &r), allow, "allow {e:?} {r:?}");
                        assert_eq!(deny_covers(&e, &me, &r), deny, "deny {e:?} {r:?}");
                        if let (Some(rl), Some(hl)) = (&reads, &hosts) {
                            let m = remembered(Answer::Always, &me, rl, hl);
                            assert_eq!(always_covers(&m, &me, &r), allow, "always {m:?} {r:?}");
                            let n = remembered(Answer::Never, &me, rl, hl);
                            assert!(!always_covers(&n, &me, &r), "never is not always");
                            assert!(never_covers(&n, &me), "never covers its identity");
                            assert!(!never_covers(&m, &me), "always is not never");
                        }
                        if allow {
                            hits += 1;
                        } else {
                            misses += 1;
                        }
                    }
                }
            }
        }
        assert!(hits > 0 && misses > 0);
    }

    /// A covered request that grows by one switch or one host the entry
    /// does not list is no longer covered (P11).
    #[test]
    fn grown_request_not_covered() {
        let me = id(ROOT, ORIGIN);
        let mut grown = 0;
        for reads in lists(&NAMES) {
            for hosts in lists(&HOSTS) {
                let e = entry(Some(ORIGIN), reads.clone(), hosts.clone());
                let m = match (&reads, &hosts) {
                    (Some(rl), Some(hl)) => Some(remembered(Answer::Always, &me, rl, hl)),
                    _ => None,
                };
                for w in subsets(&NAMES) {
                    for h in subsets(&HOSTS) {
                        let r = request(&w, &h);
                        let cover = |r: &Request| {
                            (
                                allow_covers(&e, &me, r),
                                m.as_ref().map(|m| always_covers(m, &me, r)),
                            )
                        };
                        let before = cover(&r);
                        let listed = |l: &Option<Vec<String>>, x: &str| {
                            l.as_ref().is_none_or(|v| v.iter().any(|y| y == x))
                        };
                        for x in NAMES
                            .iter()
                            .filter(|x| !w.contains(x) && !listed(&reads, x))
                        {
                            let mut r2 = r.clone();
                            r2.reads.push(x);
                            let after = cover(&r2);
                            if before.0 {
                                assert!(!after.0, "allow {e:?} grown by {x}");
                                grown += 1;
                            }
                            if before.1 == Some(true) {
                                assert_eq!(after.1, Some(false), "always {m:?} grown by {x}");
                            }
                        }
                        for x in HOSTS
                            .iter()
                            .filter(|x| !h.contains(x) && !listed(&hosts, x))
                        {
                            let mut r2 = r.clone();
                            r2.hosts.insert(x.to_string());
                            let after = cover(&r2);
                            if before.0 {
                                assert!(!after.0, "allow {e:?} grown by {x}");
                                grown += 1;
                            }
                            if before.1 == Some(true) {
                                assert_eq!(after.1, Some(false), "always {m:?} grown by {x}");
                            }
                        }
                    }
                }
            }
        }
        assert!(grown > 0);
    }

    /// The identity is the pair (root, origin): another origin at the same
    /// root, or the same origin at another root, is not covered.
    #[test]
    fn identity_both_parts() {
        let me = id(ROOT, ORIGIN);
        let r = request(&[NAMES[0]], &[HOSTS[0]]);
        let e = entry(Some(ORIGIN), None, None);
        let all: Vec<String> = NAMES.iter().map(|s| s.to_string()).collect();
        let hosts: Vec<String> = HOSTS.iter().map(|s| s.to_string()).collect();
        let always = remembered(Answer::Always, &me, &all, &hosts);
        let never = remembered(Answer::Never, &me, &[], &[]);
        assert!(allow_covers(&e, &me, &r) && deny_covers(&e, &me, &r));
        assert!(always_covers(&always, &me, &r) && never_covers(&never, &me));
        for other in [
            id(ROOT, "gitlab.example.com/g/b"),
            id(ROOT, ""),
            id("/home/u/other", ORIGIN),
        ] {
            assert!(!allow_covers(&e, &other, &r), "allow {other:?}");
            assert!(!deny_covers(&e, &other, &r), "deny {other:?}");
            assert!(!always_covers(&always, &other, &r), "always {other:?}");
            assert!(!never_covers(&never, &other), "never {other:?}");
        }
    }

    /// D272: an omitted origin matches any origin in a deny entry and only
    /// a project without origin in an allow entry; `origin = ""` matches only
    /// a project without origin; another root never matches (P32).
    #[test]
    fn omitted_origin() {
        let r = request(&[NAMES[0]], &[HOSTS[0]]);
        let (with, without, elsewhere) = (id(ROOT, ORIGIN), id(ROOT, ""), id("/home/u/b", ""));
        let omitted = entry(None, None, None);
        let empty = entry(Some(""), None, None);
        assert!(
            deny_covers(&omitted, &with, &r),
            "deny without origin: any origin"
        );
        assert!(deny_covers(&omitted, &without, &r));
        assert!(
            !allow_covers(&omitted, &with, &r),
            "allow without origin: no origin only"
        );
        assert!(allow_covers(&omitted, &without, &r));
        assert!(
            !deny_covers(&empty, &with, &r),
            "deny origin = \"\": no origin only"
        );
        assert!(deny_covers(&empty, &without, &r));
        assert!(!allow_covers(&empty, &with, &r));
        assert!(allow_covers(&empty, &without, &r));
        for e in [&omitted, &empty] {
            assert!(!deny_covers(e, &elsewhere, &r) && !allow_covers(e, &elsewhere, &r));
            assert!(!entry_matches(e, &elsewhere, true) && !entry_matches(e, &elsewhere, false));
        }
    }
}
