//! The remote-read gate (P §9.10, D244): which switches a repository's own
//! file widens, whether a personal entry or a remembered answer covers the
//! request, and the decision. Pure: no I/O, no environment, no terminal.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use super::ProjectPath;
use super::own_path::origin_key;
use crate::git::Remote;
use crate::registry_host::host_key;
use crate::term::is_unsafe;

/// One remote-read switch and the text the prompt shows for it.
#[derive(Debug, PartialEq, Eq)]
pub struct RemoteRead {
    pub name: &'static str,
    pub prompt: &'static str,
}

/// P §9.9's table, in its order. V1e-1/V1e-2/V1f append rows (and a
/// `SWITCH_FIELDS` row in the toolkit, and `remoteReadSwitches` in Nix).
pub const REMOTE_READ_SWITCHES: &[RemoteRead] = &[
    RemoteRead {
        name: crate::keys::name::OWN_PATH_API,
        prompt: "ask the GitLab projects API for this project's registry path",
    },
    RemoteRead {
        name: crate::keys::name::API_INCLUDES,
        prompt: "read included files of other projects through the GitLab Files API",
    },
    // D481; P §9.10 l.1688 (literal).
    RemoteRead {
        name: crate::keys::name::API_SOURCES,
        prompt: "read \"sources\" URL entries",
    },
    // D681; P §9.10 l.1731 (literal).
    RemoteRead {
        name: crate::keys::name::CHECK_UPSTREAM,
        prompt: "ask GitLab first for branch includes that have a local copy",
    },
];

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

/// The personal settings the decision reads: the folded mode and its
/// source (D250), the global `allow`/`deny` entries and whether the run
/// is in CI.
#[derive(Clone, Copy, Debug)]
pub struct GateInputs<'a> {
    pub mode: GateMode,
    pub source: ModeSource,
    pub allow: &'a [Entry],
    pub deny: &'a [Entry],
    pub ci: bool,
}

/// D469 (N1): the step of a project without identity (D274). Its raw
/// canonical `root` and `origin` (`""` without one) name it for the deny
/// entries only; allow entries and remembered answers never name it.
pub fn decide_unidentified(root: &Path, origin: &str, r: &Request, g: &GateInputs) -> Step {
    let raw = Identity {
        root: root.to_path_buf(),
        origin: origin.to_string(),
    };
    let none = GateInputs { allow: &[], ..*g };
    decide(&raw, r, &none, Vec::new)
}

/// What decided: the mode, a global entry or a remembered answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Why {
    Mode,
    Global,
    State,
}

/// The outcome of [`decide`].
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Allowed(Why),
    Denied(Why),
    /// `deny` from the env or the CLI: no entry applies.
    DenyRun(ModeSource),
    /// `deny` from the global config or the default.
    DenyMode,
    Ask {
        once: bool,
    },
}

/// P §9.10 Decision (rev 8.1), the first matching step: (1) a covering
/// deny entry; (2) `deny` from the env or the CLI; (3) a covering allow
/// entry; (4) outside CI, a remembered `never`, in every mode; (5) the
/// mode, where ask-once takes a covering remembered `always` (outside CI).
/// `state` is called at most once, only when step 4 is reached outside CI
/// (D249).
pub fn decide(
    id: &Identity,
    r: &Request,
    g: &GateInputs,
    state: impl FnOnce() -> Vec<Remembered>,
) -> Step {
    if g.deny.iter().any(|e| deny_covers(e, id, r)) {
        return Step::Denied(Why::Global);
    }
    if g.mode == GateMode::Deny && matches!(g.source, ModeSource::Env | ModeSource::Cli) {
        return Step::DenyRun(g.source);
    }
    if g.allow.iter().any(|e| allow_covers(e, id, r)) {
        return Step::Allowed(Why::Global);
    }
    let remembered = if g.ci { Vec::new() } else { state() };
    if remembered.iter().any(|m| never_covers(m, id)) {
        return Step::Denied(Why::State);
    }
    match g.mode {
        GateMode::Allow => Step::Allowed(Why::Mode),
        GateMode::Deny => Step::DenyMode,
        GateMode::Ask => Step::Ask { once: false },
        GateMode::AskOnce if remembered.iter().any(|m| always_covers(m, id, r)) => {
            Step::Allowed(Why::State)
        }
        GateMode::AskOnce => Step::Ask { once: true },
    }
}

/// An answer at the prompt (D261).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Yes,
    Always,
    No,
    Never,
}

/// One reply line, trimmed and ASCII case-insensitive: `y`/`yes` and
/// `n`/`no` in both modes, `a`/`always` and `v`/`never` only under
/// ask-once (`once`), the empty line is `No`; anything else is `None` (the
/// caller repeats the question).
pub fn parse_reply(line: &str, once: bool) -> Option<Reply> {
    match line.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Some(Reply::Yes),
        "n" | "no" | "" => Some(Reply::No),
        "a" | "always" if once => Some(Reply::Always),
        "v" | "never" if once => Some(Reply::Never),
        _ => None,
    }
}

/// Whether a remembered answer is already in the configuration (P §9.10
/// state export, PD60): an `always` when an allow entry names its identity
/// (D272) and lists all its reads and hosts (omitted means every); a
/// `never` when a deny entry names its identity and has neither `reads`
/// nor `hosts`. An entry of the other answer never counts. The toolkit
/// passes resolved roots (D267).
pub fn in_config(m: &Remembered, allow: &[Entry], deny: &[Entry]) -> bool {
    match m.answer {
        Answer::Always => allow.iter().any(|e| {
            entry_matches(e, &m.id, false)
                && subset(m.reads.iter().map(String::as_str), e.reads.as_deref())
                && subset(m.hosts.iter().map(String::as_str), e.hosts.as_deref())
        }),
        Answer::Never => deny
            .iter()
            .any(|e| entry_matches(e, &m.id, true) && e.reads.is_none() && e.hosts.is_none()),
    }
}

/// An origin in identity form (D251): `""` (a project without origin) or
/// `host[:port]/path` with `host[:port]` already in [`host_key`] form
/// (lowercase, no `:443`) and `path` a [`ProjectPath`] (M-C's rules: no
/// scheme, user, query, `%`, space, quote or control character).
pub fn valid_origin(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let Some((host, path)) = s.split_once('/') else {
        return false;
    };
    host_key(host).as_deref() == Some(host) && ProjectPath::parse(path).is_some()
}

/// A root in identity form (D251, PD61): absolute and lexically
/// normalised (no `.`, `..` or empty component, no trailing `/` except `/`
/// itself). Lexical only: no file-system access.
pub fn valid_root(p: &Path) -> bool {
    p.is_absolute()
        && p.components()
            .all(|c| !matches!(c, Component::CurDir | Component::ParentDir))
        && p.components().collect::<PathBuf>().as_os_str() == p.as_os_str()
}

/// No [`is_unsafe`] character: required of a root
/// (the origin rules already exclude every unsafe character).
pub fn printable(s: &str) -> bool {
    !s.chars().any(is_unsafe)
}

/// The identity origin of a remote: `{host[:port]}/{path}` (D259). The
/// result may still be invalid ([`valid_origin`]): [`Identity::new`] checks.
pub fn identity_origin(r: &Remote) -> String {
    format!("{}/{}", origin_key(r), r.path)
}

impl Identity {
    /// `None` unless the root is [`valid_root`] and [`printable`] and the
    /// origin is [`valid_origin`] (D251, D274).
    pub fn new(root: PathBuf, origin: String) -> Option<Self> {
        let root_ok = valid_root(&root) && root.to_str().is_some_and(printable);
        (root_ok && valid_origin(&origin)).then_some(Self { root, origin })
    }
}

/// Why an entry of the global `allow`/`deny` lists or of the state file is
/// invalid (D270): the field and, for a list item, its index; never the
/// value (K D125).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryErr {
    Root,
    Origin,
    ReadsEmpty,
    Read(usize),
    ReadsDuplicate,
    HostsEmpty,
    Host(usize),
    NeverLists,
    Date,
}

/// A global `allow`/`deny` entry, validated (D251, D270, D271): the root
/// [`valid_root`] and [`printable`]; the origin, when given,
/// [`valid_origin`] (`""` included); `reads`, when given, non-empty, each a
/// [`REMOTE_READ_SWITCHES`] name, no duplicate, stored in table order;
/// `hosts`, when given, non-empty, each a valid [`host_key`], stored as
/// the sorted, deduplicated key forms.
pub fn parse_entry(
    root: &str,
    origin: Option<&str>,
    reads: Option<&[String]>,
    hosts: Option<&[String]>,
) -> Result<Entry, EntryErr> {
    if !(valid_root(Path::new(root)) && printable(root)) {
        return Err(EntryErr::Root);
    }
    if origin.is_some_and(|o| !valid_origin(o)) {
        return Err(EntryErr::Origin);
    }
    Ok(Entry {
        root: PathBuf::from(root),
        origin: origin.map(str::to_string),
        reads: reads.map(reads_of).transpose()?,
        hosts: hosts.map(hosts_of).transpose()?,
    })
}

/// Non-empty, each a [`REMOTE_READ_SWITCHES`] name, no duplicate; table
/// order.
fn reads_of(r: &[String]) -> Result<Vec<String>, EntryErr> {
    if r.is_empty() {
        return Err(EntryErr::ReadsEmpty);
    }
    for (i, name) in r.iter().enumerate() {
        if !REMOTE_READ_SWITCHES.iter().any(|s| s.name == name) {
            return Err(EntryErr::Read(i));
        }
        if r[..i].contains(name) {
            return Err(EntryErr::ReadsDuplicate);
        }
    }
    Ok(REMOTE_READ_SWITCHES
        .iter()
        .filter(|s| r.iter().any(|n| n == s.name))
        .map(|s| s.name.to_string())
        .collect())
}

/// Non-empty, each a valid `host_key`; the sorted, deduplicated key forms.
fn hosts_of(h: &[String]) -> Result<Vec<String>, EntryErr> {
    if h.is_empty() {
        return Err(EntryErr::HostsEmpty);
    }
    let keys = h
        .iter()
        .enumerate()
        .map(|(i, x)| host_key(x).ok_or(EntryErr::Host(i)))
        .collect::<Result<BTreeSet<_>, _>>()?;
    Ok(keys.into_iter().collect())
}

/// A state-file entry, validated with [`parse_entry`]'s rules (D270): an
/// [`Identity::new`] identity, an `always` with both lists, a `never`
/// with neither ([`EntryErr::NeverLists`]), and `date` as `YYYY-MM-DD` in
/// ASCII digits.
pub fn parse_remembered(
    root: &str,
    origin: &str,
    answer: Answer,
    reads: Option<&[String]>,
    hosts: Option<&[String]>,
    date: &str,
) -> Result<Remembered, EntryErr> {
    let Some(id) = Identity::new(PathBuf::from(root), origin.to_string()) else {
        let root_ok = valid_root(Path::new(root)) && printable(root);
        return Err(if root_ok {
            EntryErr::Origin
        } else {
            EntryErr::Root
        });
    };
    let (reads, hosts) = match answer {
        Answer::Always => (
            reads_of(reads.unwrap_or_default())?,
            hosts_of(hosts.unwrap_or_default())?,
        ),
        Answer::Never if reads.is_some() || hosts.is_some() => {
            return Err(EntryErr::NeverLists);
        }
        Answer::Never => (Vec::new(), Vec::new()),
    };
    if !iso_date_shape(date) {
        return Err(EntryErr::Date);
    }
    Ok(Remembered {
        id,
        answer,
        reads,
        hosts,
        date: date.to_string(),
    })
}

/// `YYYY-MM-DD` in ASCII digits (the shape only).
fn iso_date_shape(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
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
        assert_eq!(
            all,
            vec![
                crate::keys::name::OWN_PATH_API,
                crate::keys::name::API_INCLUDES,
                crate::keys::name::API_SOURCES,
                crate::keys::name::CHECK_UPSTREAM,
                TEST_SWITCH.name
            ]
        );
    }

    /// V1e1b.T12 (D481; P §9.10 l.1688, rev. 2 M2): `api-sources` follows
    /// `api-includes`, its prompt literal as P fixes it.
    #[test]
    fn api_sources_row_follows_api_includes() {
        let at = |n: &str| REMOTE_READ_SWITCHES.iter().position(|r| r.name == n);
        let includes = at(crate::keys::name::API_INCLUDES).expect("api-includes row");
        let row = REMOTE_READ_SWITCHES
            .get(includes + 1)
            .expect("a row after api-includes");
        assert_eq!(
            row,
            &RemoteRead {
                name: "api-sources",
                prompt: "read \"sources\" URL entries",
            }
        );
        assert_eq!(row.name, crate::keys::name::API_SOURCES);
    }

    /// V1e2b.T11 (D681; P §9.10 l.1731): `check-upstream` follows
    /// `api-sources`, its prompt literal as P fixes it.
    #[test]
    fn check_upstream_row_follows_api_sources() {
        let at = |n: &str| REMOTE_READ_SWITCHES.iter().position(|r| r.name == n);
        let sources = at(crate::keys::name::API_SOURCES).expect("api-sources row");
        let row = REMOTE_READ_SWITCHES
            .get(sources + 1)
            .expect("a row after api-sources");
        assert_eq!(
            row,
            &RemoteRead {
                name: "check-upstream",
                prompt: "ask GitLab first for branch includes that have a local copy",
            }
        );
        assert_eq!(row.name, crate::keys::name::CHECK_UPSTREAM);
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

    use GateMode::{Allow, Ask, AskOnce, Deny};
    use ModeSource::{Cli, Default as Dflt, Env, Global};

    /// The (mode, source) pairs a run can have (`deny` and `allow` by
    /// default, global, env and CLI; `ask`/`ask-once` from the global config).
    const MODES: [(GateMode, ModeSource); 9] = [
        (Allow, Dflt),
        (Allow, Global),
        (Allow, Env),
        (Allow, Cli),
        (Ask, Global),
        (AskOnce, Global),
        (Deny, Global),
        (Deny, Env),
        (Deny, Cli),
    ];

    fn inputs<'a>(
        (mode, source): (GateMode, ModeSource),
        allow: &'a [Entry],
        deny: &'a [Entry],
        ci: bool,
    ) -> GateInputs<'a> {
        GateInputs {
            mode,
            source,
            allow,
            deny,
            ci,
        }
    }

    fn strings(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    /// One row per step, plus PT-C26's and PT-C28's rows.
    #[test]
    fn decide_order() {
        let me = id(ROOT, ORIGIN);
        let r = request(&[NAMES[0]], &[HOSTS[0]]);
        let cov = vec![entry(Some(ORIGIN), None, None)];
        let always = remembered(
            Answer::Always,
            &me,
            &strings(&[NAMES[0]]),
            &strings(&[HOSTS[0]]),
        );
        let narrow = remembered(
            Answer::Always,
            &me,
            &strings(&[NAMES[0]]),
            &strings(&[HOSTS[1]]),
        );
        let never = remembered(Answer::Never, &me, &[], &[]);
        let none: Vec<Entry> = vec![];
        type Row<'a> = (
            &'a str,
            (GateMode, ModeSource),
            &'a [Entry],
            &'a [Entry],
            Vec<Remembered>,
            bool,
            Step,
        );
        #[rustfmt::skip]
        let rows: Vec<Row> = vec![
            ("1 deny + allow entries", (Allow, Global), &cov, &cov, vec![], false, Step::Denied(Why::Global)),
            ("1 deny entry under allow", (Allow, Dflt), &none, &cov, vec![], false, Step::Denied(Why::Global)),
            ("1 deny entry under env allow", (Allow, Env), &none, &cov, vec![], false, Step::Denied(Why::Global)),
            ("2 env deny + allow entry", (Deny, Env), &cov, &none, vec![], false, Step::DenyRun(Env)),
            ("2 cli deny + allow entry", (Deny, Cli), &cov, &none, vec![], false, Step::DenyRun(Cli)),
            ("2 env deny + never", (Deny, Env), &none, &none, vec![never.clone()], false, Step::DenyRun(Env)),
            ("3 global deny + allow entry", (Deny, Global), &cov, &none, vec![], false, Step::Allowed(Why::Global)),
            ("3 never + allow entry", (AskOnce, Global), &cov, &none, vec![never.clone()], false, Step::Allowed(Why::Global)),
            ("4 never, default allow", (Allow, Dflt), &none, &none, vec![never.clone()], false, Step::Denied(Why::State)),
            ("4 never, global allow", (Allow, Global), &none, &none, vec![never.clone()], false, Step::Denied(Why::State)),
            ("4 never, env allow", (Allow, Env), &none, &none, vec![never.clone()], false, Step::Denied(Why::State)),
            ("4 never, ask", (Ask, Global), &none, &none, vec![never.clone()], false, Step::Denied(Why::State)),
            ("4 never, ask-once", (AskOnce, Global), &none, &none, vec![always.clone(), never.clone()], false, Step::Denied(Why::State)),
            ("4 never, global deny", (Deny, Global), &none, &none, vec![never.clone()], false, Step::Denied(Why::State)),
            ("4 never in CI", (Allow, Global), &none, &none, vec![never.clone()], true, Step::Allowed(Why::Mode)),
            ("5 allow", (Allow, Dflt), &none, &none, vec![], false, Step::Allowed(Why::Mode)),
            ("5 cli allow", (Allow, Cli), &none, &none, vec![], false, Step::Allowed(Why::Mode)),
            ("5 always under allow", (Allow, Global), &none, &none, vec![always.clone()], false, Step::Allowed(Why::Mode)),
            ("5 global deny", (Deny, Global), &none, &none, vec![], false, Step::DenyMode),
            ("5 always under global deny", (Deny, Global), &none, &none, vec![always.clone()], false, Step::DenyMode),
            ("5 ask", (Ask, Global), &none, &none, vec![], false, Step::Ask { once: false }),
            ("5 always under ask", (Ask, Global), &none, &none, vec![always.clone()], false, Step::Ask { once: false }),
            ("5 ask-once", (AskOnce, Global), &none, &none, vec![], false, Step::Ask { once: true }),
            ("5 ask-once + always", (AskOnce, Global), &none, &none, vec![always.clone()], false, Step::Allowed(Why::State)),
            ("5 ask-once + narrower always", (AskOnce, Global), &none, &none, vec![narrow.clone()], false, Step::Ask { once: true }),
            ("5 ask-once + always in CI", (AskOnce, Global), &none, &none, vec![always.clone()], true, Step::Ask { once: true }),
        ];
        for (label, mode, allow, deny, state, ci, want) in rows {
            let got = decide(&me, &r, &inputs(mode, allow, deny, ci), || state);
            assert_eq!(got, want, "{label}");
        }
    }

    /// I-CI, D249: in CI the state is never read, in every mode (P12).
    #[test]
    fn decide_ci_never_reads_state() {
        let me = id(ROOT, ORIGIN);
        let r = request(&[NAMES[0]], &[HOSTS[0]]);
        let other = [entry(Some("gitlab.example.com/g/b"), None, None)];
        for mode in MODES {
            for list in [&[][..], &other[..]] {
                let g = inputs(mode, list, list, true);
                let _ = decide(&me, &r, &g, || panic!("state read in CI under {mode:?}"));
            }
        }
    }

    /// D249: the state is read only when steps 1–3 do not decide, and once.
    #[test]
    fn decide_state_lazy() {
        let me = id(ROOT, ORIGIN);
        let r = request(&[NAMES[0]], &[HOSTS[0]]);
        let cov = vec![entry(Some(ORIGIN), None, None)];
        let count = |mode, allow: &[Entry], deny: &[Entry], ci| {
            let reads = std::cell::Cell::new(0);
            let _ = decide(&me, &r, &inputs(mode, allow, deny, ci), || {
                reads.set(reads.get() + 1);
                vec![]
            });
            reads.get()
        };
        for mode in MODES {
            assert_eq!(count(mode, &[], &cov, false), 0, "deny entry, {mode:?}");
            if mode.0 != Deny || mode.1 == Global {
                assert_eq!(count(mode, &cov, &[], false), 0, "allow entry, {mode:?}");
            }
            let want = usize::from(!matches!(mode, (Deny, Env | Cli)));
            assert_eq!(count(mode, &[], &[], false), want, "no entry, {mode:?}");
            assert_eq!(count(mode, &[], &[], true), 0, "CI, {mode:?}");
        }
    }

    /// §13.3 P-decide (plan review M6): brute force over identities,
    /// requests, entry lists, remembered answers, modes and CI against an
    /// oracle written from P §9.10's rules.
    #[test]
    fn decide_property() {
        let (r1, r2, o1) = (ROOT, "/home/u/b", ORIGIN);
        let (own, test) = (NAMES[0], NAMES[1]);
        let (h1, h2) = (HOSTS[0], HOSTS[1]);
        let ids = [id(r1, o1), id(r1, "")];
        let requests = [
            request(&[own], &[h1]),
            request(&[own, test], &[h1]),
            request(&[own], &[h1, h2]),
        ];
        let mut candidates = vec![];
        for root in [r1, r2] {
            for origin in [None, Some(o1)] {
                for reads in [None, Some(strings(&[own]))] {
                    for hosts in [None, Some(strings(&[h1]))] {
                        candidates.push(Entry {
                            root: root.into(),
                            origin: origin.map(String::from),
                            reads: reads.clone(),
                            hosts: hosts.clone(),
                        });
                    }
                }
            }
        }
        let lists: Vec<Vec<Entry>> = std::iter::once(vec![])
            .chain(candidates.iter().map(|e| vec![e.clone()]))
            .collect();
        let answers = [
            remembered(
                Answer::Always,
                &ids[0],
                &strings(&[own, test]),
                &strings(&[h1, h2]),
            ),
            remembered(Answer::Always, &ids[0], &strings(&[own]), &strings(&[h1])),
            remembered(Answer::Never, &ids[0], &[], &[]),
            remembered(Answer::Never, &ids[1], &[], &[]),
        ];
        let states: Vec<Vec<Remembered>> = (0..16u32)
            .filter(|m| m.count_ones() <= 2)
            .map(|m| {
                (0..4)
                    .filter(|i| m >> i & 1 == 1)
                    .map(|i| answers[i].clone())
                    .collect()
            })
            .collect();

        // The oracle's own reading of P §9.10 Entries.
        let names = |e: &Entry, i: &Identity, deny: bool| {
            e.root == i.root
                && e.origin
                    .as_deref()
                    .map_or(deny || i.origin.is_empty(), |o| o == i.origin)
        };
        fn as_set(l: &[String]) -> BTreeSet<&str> {
            l.iter().map(String::as_str).collect()
        }
        let mut seen = BTreeSet::new();
        for i in &ids {
            for r in &requests {
                let w: BTreeSet<&str> = r.reads.iter().copied().collect();
                let h: BTreeSet<&str> = r.hosts.iter().map(String::as_str).collect();
                let within = |l: &Option<Vec<String>>, x: &BTreeSet<&str>| {
                    l.as_deref().is_none_or(|l| x.is_subset(&as_set(l)))
                };
                let touches = |l: &Option<Vec<String>>, x: &BTreeSet<&str>| {
                    l.as_deref().is_none_or(|l| !x.is_disjoint(&as_set(l)))
                };
                for allow in &lists {
                    let allow_cov = allow.iter().any(|e| {
                        names(e, i, false) && within(&e.reads, &w) && within(&e.hosts, &h)
                    });
                    for deny in &lists {
                        let deny_cov = deny.iter().any(|e| {
                            names(e, i, true) && touches(&e.reads, &w) && touches(&e.hosts, &h)
                        });
                        for state in &states {
                            let never_cov = state
                                .iter()
                                .any(|m| m.answer == Answer::Never && m.id == *i);
                            let always_cov = state.iter().any(|m| {
                                m.answer == Answer::Always
                                    && m.id == *i
                                    && w.is_subset(&as_set(&m.reads))
                                    && h.is_subset(&as_set(&m.hosts))
                            });
                            for mode in MODES {
                                for ci in [false, true] {
                                    let g = inputs(mode, allow, deny, ci);
                                    let step = decide(i, r, &g, || state.clone());
                                    let ctx = || {
                                        format!(
                                            "{i:?} {r:?} allow {allow:?} deny {deny:?} state {state:?} {mode:?} ci {ci} -> {step:?}"
                                        )
                                    };
                                    let allowed = matches!(step, Step::Allowed(_));
                                    // (i) a covering deny entry wins.
                                    if deny_cov {
                                        assert_eq!(
                                            step,
                                            Step::Denied(Why::Global),
                                            "(i) {}",
                                            ctx()
                                        );
                                    }
                                    // (ii) env/CLI deny never applies.
                                    if matches!(mode, (Deny, Env | Cli)) {
                                        assert!(!allowed, "(ii) {}", ctx());
                                    }
                                    // (iii) never without a covering allow entry, outside CI.
                                    if !ci && never_cov && !allow_cov {
                                        assert!(!allowed, "(iii) {}", ctx());
                                    }
                                    // (iv) always decides only under ask-once outside CI.
                                    if step == Step::Allowed(Why::State) {
                                        assert!(
                                            mode.0 == AskOnce && !ci && always_cov,
                                            "(iv) {}",
                                            ctx()
                                        );
                                    }
                                    // (v) a prompt only under ask or ask-once.
                                    if matches!(step, Step::Ask { .. }) {
                                        assert!(matches!(mode.0, Ask | AskOnce), "(v) {}", ctx());
                                    }
                                    seen.insert(format!("{step:?}"));
                                }
                            }
                        }
                    }
                }
            }
        }
        // The universe reaches every outcome.
        assert_eq!(seen.len(), 10, "{seen:?}");
    }

    #[test]
    fn reply_table() {
        use Reply::{Always, Never, No, Yes};
        // (line, under ask, under ask-once)
        let rows: [(&str, Option<Reply>, Option<Reply>); 10] = [
            ("y", Some(Yes), Some(Yes)),
            ("YES", Some(Yes), Some(Yes)),
            (" a ", None, Some(Always)),
            ("always", None, Some(Always)),
            ("v", None, Some(Never)),
            ("NEVER", None, Some(Never)),
            ("n", Some(No), Some(No)),
            ("", Some(No), Some(No)),
            ("x", None, None),
            ("yes please", None, None),
        ];
        for (line, ask, ask_once) in rows {
            assert_eq!(parse_reply(line, false), ask, "ask {line:?}");
            assert_eq!(parse_reply(line, true), ask_once, "ask-once {line:?}");
        }
    }

    /// PT-C30's rows (P21) and D272's omitted origin.
    #[test]
    fn in_config_same_answer() {
        let own = strings(&[NAMES[0]]);
        let gl = strings(&["gitlab.example.com"]);
        let (ida, idb, idc) = (
            id("/home/u/a", "gitlab.example.com/g/a"),
            id("/home/u/b", "gitlab.example.com/g/b"),
            id("/home/u/c", "gitlab.example.com/g/c"),
        );
        let a = remembered(Answer::Always, &ida, &own, &gl);
        let b = remembered(Answer::Never, &idb, &[], &[]);
        let c = remembered(Answer::Always, &idc, &own, &gl);
        let at = |i: &Identity,
                  origin: Option<&str>,
                  reads: Option<&[&str]>,
                  hosts: Option<&[&str]>| Entry {
            root: i.root.clone(),
            origin: origin.map(String::from),
            reads: reads.map(strings),
            hosts: hosts.map(strings),
        };
        let of = |i: &Identity| Some(i.origin.clone());
        let c_allow = Entry {
            origin: of(&idc),
            ..at(&idc, None, None, None)
        };
        let b_narrow = Entry {
            origin: of(&idb),
            ..at(&idb, None, Some(&[NAMES[0]]), None)
        };
        let b_deny = Entry {
            origin: of(&idb),
            ..at(&idb, None, None, None)
        };
        let a_super = Entry {
            origin: of(&ida),
            ..at(
                &ida,
                None,
                Some(&[NAMES[0], NAMES[1]]),
                Some(&["gitlab.example.com", "other.example"]),
            )
        };
        let a_narrow = Entry {
            origin: of(&ida),
            ..at(&ida, None, None, Some(&["other.example"]))
        };
        type Row<'a> = (&'a str, &'a Remembered, Vec<Entry>, Vec<Entry>, bool);
        let a_deny = Entry {
            origin: of(&ida),
            ..at(&ida, None, None, None)
        };
        #[rustfmt::skip]
        let rows: [Row; 12] = [
            ("C covered by allow", &c, vec![c_allow.clone()], vec![b_narrow.clone()], true),
            ("A not covered", &a, vec![c_allow.clone()], vec![b_narrow.clone()], false),
            ("B under a narrower deny", &b, vec![c_allow.clone()], vec![b_narrow.clone()], false),
            ("B under a whole deny", &b, vec![], vec![b_deny.clone()], true),
            ("B under an allow entry", &b, vec![b_deny.clone()], vec![], false),
            ("A under a superset allow", &a, vec![a_super], vec![], true),
            ("A under a narrower allow", &a, vec![a_narrow], vec![], false),
            ("always next to a deny", &a, vec![], vec![a_deny], false),
            ("never, deny without origin", &b, vec![], vec![at(&idb, None, None, None)], true),
            ("never, deny with another origin", &b, vec![], vec![at(&idb, Some("gitlab.example.com/g/x"), None, None)], false),
            ("always, allow without origin", &a, vec![at(&ida, None, None, None)], vec![], false),
            ("always, allow at another root", &a, vec![Entry { origin: of(&ida), ..at(&idc, None, None, None) }], vec![], false),
        ];
        for (label, m, allow, deny, want) in rows {
            assert_eq!(in_config(m, &allow, &deny), want, "{label}");
        }
    }

    #[test]
    fn origin_shape() {
        let rows = [
            ("gitlab.example.com/g/a", true),
            ("gitlab.example.com:8443/g/a", true),
            ("gitlab.example.com/g/sub/a.b_c-d", true),
            ("[::1]:8443/g/a", true),
            ("", true),
            ("https://gitlab.example.com/g/a", false),
            ("u:tok@gitlab.example.com/g/a", false),
            ("gitlab.example.com/g/a?x", false),
            ("gitlab.example.com/g/a#x", false),
            ("gitlab.example.com/g/%2e", false),
            ("GitLab.example.com/g/a", false),
            ("gitlab.example.com:443/g/a", false),
            ("gitlab.example.com", false),
            ("gitlab.example.com/", false),
            ("gitlab.example.com/a", false),
            ("gitlab.example.com/g/../a", false),
            ("gitlab.example.com/g/a/", false),
            ("gitlab.example.com/g/a b", false),
            ("gitlab.example.com/g/\"a", false),
            ("gitlab.example.com/g/${a}", false),
            ("gitlab.example.com/g/\u{e4}", false),
            ("gitlab.example.com/g/a\u{1b}", false),
            ("gitlab.example.com/g/a\u{202e}", false),
        ];
        for (origin, want) in rows {
            assert_eq!(valid_origin(origin), want, "{origin:?}");
        }
    }

    #[test]
    fn root_lexical() {
        let rows = [
            ("/home/u/a", true),
            ("/", true),
            ("/home/u/a b/\u{fc}", true),
            ("a/b", false),
            ("", false),
            ("/home/u/../a", false),
            ("/home/u/./a", false),
            ("/home//u/a", false),
            ("/home/u/a/", false),
        ];
        for (root, want) in rows {
            assert_eq!(valid_root(Path::new(root)), want, "{root:?}");
            let id = Identity::new(PathBuf::from(root), String::new());
            assert_eq!(id.is_some(), want, "Identity::new({root:?})");
        }
        // Lexically valid, but not printable: no identity (D274).
        for root in ["/home/u/a\nb", "/home/u/a\u{1b}[31m", "/home/u/\u{202e}a"] {
            assert!(valid_root(Path::new(root)), "{root:?}");
            assert!(!printable(root), "{root:?}");
            assert_eq!(
                Identity::new(PathBuf::from(root), String::new()),
                None,
                "{root:?}"
            );
        }
        assert!(printable("/home/u/\u{fc}/\u{e4}"));
        // Either invalid part refuses the identity.
        assert_eq!(Identity::new(PathBuf::from(ROOT), "u@h/g/a".into()), None);
        assert_eq!(
            Identity::new(PathBuf::from(ROOT), ORIGIN.into()),
            Some(id(ROOT, ORIGIN))
        );
    }

    #[test]
    fn identity_of_remote() {
        let remote = |url: &str| {
            crate::git::parse_remote_url(url).unwrap_or_else(|| panic!("{url} must parse"))
        };
        let rows = [
            (
                "https://u:tok@GitLab.Example.com:8443/g/a.git",
                "gitlab.example.com:8443/g/a",
            ),
            (
                "https://gitlab.example.com:443/g/sub/a",
                "gitlab.example.com/g/sub/a",
            ),
            ("git@gitlab.example.com:g/a.git", "gitlab.example.com/g/a"),
            (
                "ssh://git@gitlab.example.com:2222/g/a.git",
                "gitlab.example.com/g/a",
            ),
        ];
        for (url, want) in rows {
            let origin = identity_origin(&remote(url));
            assert_eq!(origin, want, "{url}");
            assert_eq!(
                Identity::new(PathBuf::from(ROOT), origin),
                Some(id(ROOT, want)),
                "{url}"
            );
        }
        let with_port = Remote {
            host: "gitlab.example.com".into(),
            port: Some(8443),
            path: "g/a".into(),
        };
        assert_eq!(identity_origin(&with_port), "gitlab.example.com:8443/g/a");
        // A path outside ProjectPath gives no identity (D274).
        let odd = Remote {
            path: "g/a%2e".into(),
            ..with_port
        };
        assert_eq!(
            Identity::new(PathBuf::from(ROOT), identity_origin(&odd)),
            None
        );
    }

    /// One `parse_entry` row: label, root, origin, reads, hosts, outcome.
    type EntryRow<'a> = (
        &'a str,
        &'a str,
        Option<&'a str>,
        Option<Vec<String>>,
        Option<Vec<String>>,
        Result<Entry, EntryErr>,
    );

    #[test]
    fn entry_validation() {
        let ok = |origin: Option<&str>, reads: Option<&[&str]>, hosts: Option<&[&str]>| {
            Ok(Entry {
                root: PathBuf::from(ROOT),
                origin: origin.map(str::to_string),
                reads: reads.map(strings),
                hosts: hosts.map(strings),
            })
        };
        let own = Some(strings(&["own-path-api"]));
        let host = Some(strings(&["gitlab.example.com"]));
        let rows: Vec<EntryRow> = vec![
            (
                "all lists omitted",
                ROOT,
                None,
                None,
                None,
                ok(None, None, None),
            ),
            (
                "origin \"\"",
                ROOT,
                Some(""),
                None,
                None,
                ok(Some(""), None, None),
            ),
            (
                "all given",
                ROOT,
                Some(ORIGIN),
                own.clone(),
                host.clone(),
                ok(
                    Some(ORIGIN),
                    Some(&["own-path-api"]),
                    Some(&["gitlab.example.com"]),
                ),
            ),
            (
                "relative root",
                "home/u/app",
                None,
                None,
                None,
                Err(EntryErr::Root),
            ),
            (
                "trailing / root",
                "/home/u/app/",
                None,
                None,
                None,
                Err(EntryErr::Root),
            ),
            (
                "root with ESC",
                "/home/u/a\u{1b}",
                None,
                None,
                None,
                Err(EntryErr::Root),
            ),
            (
                "root with LF",
                "/home/u/a\nb",
                None,
                None,
                None,
                Err(EntryErr::Root),
            ),
            (
                "origin with user",
                ROOT,
                Some("u:tok@h/g/a"),
                None,
                None,
                Err(EntryErr::Origin),
            ),
            (
                "origin with scheme",
                ROOT,
                Some("https://gitlab.example.com/g/a"),
                None,
                None,
                Err(EntryErr::Origin),
            ),
            (
                "reads = []",
                ROOT,
                None,
                Some(vec![]),
                None,
                Err(EntryErr::ReadsEmpty),
            ),
            (
                "unknown read",
                ROOT,
                None,
                Some(strings(&["own-path-ap"])),
                None,
                Err(EntryErr::Read(0)),
            ),
            (
                "unknown second read",
                ROOT,
                None,
                Some(strings(&["own-path-api", "no-such-read"])),
                None,
                Err(EntryErr::Read(1)),
            ),
            (
                "duplicate read",
                ROOT,
                None,
                Some(strings(&["own-path-api", "own-path-api"])),
                None,
                Err(EntryErr::ReadsDuplicate),
            ),
            (
                "hosts = []",
                ROOT,
                None,
                None,
                Some(vec![]),
                Err(EntryErr::HostsEmpty),
            ),
            (
                "host with space",
                ROOT,
                None,
                None,
                Some(strings(&["a b"])),
                Err(EntryErr::Host(0)),
            ),
            (
                "host with ESC",
                ROOT,
                None,
                None,
                Some(strings(&["h\u{1b}.example"])),
                Err(EntryErr::Host(0)),
            ),
            (
                "second host with scheme",
                ROOT,
                None,
                None,
                Some(strings(&["gitlab.example.com", "https://h.example"])),
                Err(EntryErr::Host(1)),
            ),
            (
                "host in key form",
                ROOT,
                None,
                None,
                Some(strings(&["GitLab.Example.com:443"])),
                ok(None, None, Some(&["gitlab.example.com"])),
            ),
            (
                "hosts sorted, deduplicated",
                ROOT,
                None,
                None,
                Some(strings(&["b.example", "a.example:8443", "B.example"])),
                ok(None, None, Some(&["a.example:8443", "b.example"])),
            ),
            (
                "the first error wins",
                "rel",
                Some("u@h/g/a"),
                Some(vec![]),
                Some(vec![]),
                Err(EntryErr::Root),
            ),
        ];
        for (label, root, origin, reads, hosts, want) in rows {
            let got = parse_entry(root, origin, reads.as_deref(), hosts.as_deref());
            assert_eq!(got, want, "{label}");
        }
    }

    #[test]
    fn remembered_validation() {
        let own = strings(&["own-path-api"]);
        let host = strings(&["gitlab.example.com"]);
        let parse =
            |root: &str,
             origin: &str,
             answer: Answer,
             reads: Option<&[String]>,
             hosts: Option<&[String]>,
             date: &str| { parse_remembered(root, origin, answer, reads, hosts, date) };
        let date = "2026-11-21";
        let always = |reads, hosts| parse(ROOT, ORIGIN, Answer::Always, reads, hosts, date);
        let never = |reads, hosts| parse(ROOT, ORIGIN, Answer::Never, reads, hosts, date);
        let want_always = Remembered {
            id: id(ROOT, ORIGIN),
            answer: Answer::Always,
            reads: own.clone(),
            hosts: host.clone(),
            date: date.into(),
        };
        assert_eq!(always(Some(&own), Some(&host)), Ok(want_always.clone()));
        let keyed = strings(&["GitLab.example.com:443", "gitlab.example.com"]);
        assert_eq!(always(Some(&own), Some(&keyed)), Ok(want_always));
        assert_eq!(
            never(None, None),
            Ok(Remembered {
                id: id(ROOT, ORIGIN),
                answer: Answer::Never,
                reads: vec![],
                hosts: vec![],
                date: date.into(),
            })
        );
        assert_eq!(never(Some(&own), None), Err(EntryErr::NeverLists));
        assert_eq!(never(None, Some(&host)), Err(EntryErr::NeverLists));
        assert_eq!(always(Some(&own), None), Err(EntryErr::HostsEmpty));
        assert_eq!(always(None, Some(&host)), Err(EntryErr::ReadsEmpty));
        assert_eq!(always(Some(&own), Some(&[])), Err(EntryErr::HostsEmpty));
        assert_eq!(always(Some(&[]), Some(&host)), Err(EntryErr::ReadsEmpty));
        let bad_read = strings(&["own-path-api", "x"]);
        assert_eq!(always(Some(&bad_read), Some(&host)), Err(EntryErr::Read(1)));
        assert_eq!(
            always(Some(&own), Some(&strings(&["a b"]))),
            Err(EntryErr::Host(0))
        );
        for bad in [
            "2026-1-1",
            "2026-11-2x",
            "2026-11-21 ",
            "+026-11-21",
            "2026/11/21",
            "",
        ] {
            let got = parse(ROOT, ORIGIN, Answer::Never, None, None, bad);
            assert_eq!(got, Err(EntryErr::Date), "{bad:?}");
        }
        let at = parse(
            ROOT,
            "u@gitlab.example.com/g/a",
            Answer::Never,
            None,
            None,
            date,
        );
        assert_eq!(at, Err(EntryErr::Origin));
        for root in ["home/u/app", "/home/u/a\u{1b}"] {
            let got = parse(root, "", Answer::Never, None, None, date);
            assert_eq!(got, Err(EntryErr::Root), "{root:?}");
        }
        let loose = parse(ROOT, "", Answer::Never, None, None, date);
        assert_eq!(loose.map(|m| m.id), Ok(id(ROOT, "")));
    }

    /// D469 (N1): a root-only deny entry applies to a project without
    /// identity (D274), matched on its raw canonical root and no origin.
    #[test]
    fn deny_root_entry_applies_without_identity() {
        let deny = vec![entry(None, None, None)];
        let g = inputs((Allow, Global), &[], &deny, false);
        let r = request(&[NAMES[0]], &[HOSTS[0]]);
        let step = decide_unidentified(Path::new(ROOT), "", &r, &g);
        assert_eq!(step, Step::Denied(Why::Global));
    }

    /// D469 (N1): another deny entry (its origin, its reads or hosts)
    /// applies to a project without identity when it names its raw origin.
    #[test]
    fn deny_other_entry_applies_without_identity() {
        let deny = vec![entry(Some(ORIGIN), Some(strings(&[NAMES[0]])), None)];
        let g = inputs((Allow, Global), &[], &deny, false);
        let r = request(&[NAMES[0]], &[HOSTS[0]]);
        let step = decide_unidentified(Path::new(ROOT), ORIGIN, &r, &g);
        assert_eq!(step, Step::Denied(Why::Global));
        // Another origin is not named by it.
        let other = decide_unidentified(Path::new(ROOT), "x.example/g/b", &r, &g);
        assert_eq!(other, Step::Allowed(Why::Mode));
    }
}
