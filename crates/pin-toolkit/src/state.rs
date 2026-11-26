//! The remembered remote-read answers (P §9.10 "State file", D252, D253):
//! `$XDG_STATE_HOME/pin-toolkit/remote-reads.toml`, written by the tool
//! after a prompt's `a`/`v` and by `state prune`, never in the global
//! config. Its entries are validated with the global lists' rules
//! (pin-core `parse_remembered`, D270).

use std::path::Path;

use pin_core::policy::remote_gate::{Answer, EntryErr, Remembered, parse_remembered};
use serde::Deserialize;

use crate::config::{Owner, toml_error};
use crate::export::toml_str;

/// The parsed state file: its entries, one per identity, in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateFile {
    pub entries: Vec<Remembered>,
}

/// `text` as a state file: `version = 1` and `[[repository]]` tables
/// (`root`, `origin`, `answer`, `reads`, `hosts`, `date`; no other key),
/// each entry valid (D270) and no identity twice. The reason names the
/// entry and field, never a value (K D125); TOML errors are redacted
/// (`config::toml_error`).
pub fn parse(text: &str) -> Result<StateFile, String> {
    // The version first, so another version's layout is reported as such.
    let table: toml::Table = toml::from_str(text).map_err(|e| toml_error(&e, text))?;
    if table.get("version").and_then(toml::Value::as_integer) != Some(1) {
        return Err("expected version = 1".to_string());
    }
    let raw: StateToml = toml::from_str(text).map_err(|e| toml_error(&e, text))?;
    let mut entries: Vec<Remembered> = Vec::with_capacity(raw.repository.len());
    for (i, r) in raw.repository.iter().enumerate() {
        let answer = match r.answer {
            AnswerToml::Always => Answer::Always,
            AnswerToml::Never => Answer::Never,
        };
        let (reads, hosts) = (r.reads.as_deref(), r.hosts.as_deref());
        let m = parse_remembered(&r.root, &r.origin, answer, reads, hosts, &r.date)
            .map_err(|e| format!("invalid entry {i} ({})", field(e)))?;
        if entries.iter().any(|x| x.id == m.id) {
            return Err(format!("invalid entry {i} (duplicate root and origin)"));
        }
        entries.push(m);
    }
    Ok(StateFile { entries })
}

/// The file's layout (F.16).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateToml {
    #[serde(rename = "version")]
    _version: i64,
    #[serde(default)]
    repository: Vec<RepoToml>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RepoToml {
    root: String,
    origin: String,
    answer: AnswerToml,
    reads: Option<Vec<String>>,
    hosts: Option<Vec<String>>,
    date: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum AnswerToml {
    Always,
    Never,
}

/// The field an [`EntryErr`] names, without its value; indices count
/// from 0 like every `[i]` in a config error.
fn field(e: EntryErr) -> String {
    match e {
        EntryErr::Root => "root".to_string(),
        EntryErr::Origin => "origin".to_string(),
        EntryErr::ReadsEmpty => "reads: empty".to_string(),
        EntryErr::Read(j) => format!("reads[{j}]"),
        EntryErr::ReadsDuplicate => "reads: duplicate".to_string(),
        EntryErr::HostsEmpty => "hosts: empty".to_string(),
        EntryErr::Host(j) => format!("hosts[{j}]"),
        EntryErr::NeverLists => "reads or hosts on a never answer".to_string(),
        EntryErr::Date => "date".to_string(),
    }
}

/// The file text: two header comments, `version = 1`, the entries sorted
/// by (root, origin), every string through `export::toml_str`.
pub fn render(file: &StateFile) -> String {
    let mut entries: Vec<&Remembered> = file.entries.iter().collect();
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = String::from(
        "# Written by pin-toolkit (repo-remote-reads mode = \"ask-once\").\n\
         # Delete an entry, or this file, to be asked again.\n\
         version = 1\n",
    );
    for m in entries {
        out.push_str("\n[[repository]]\n");
        out.push_str(&format!(
            "root = {}\n",
            toml_str(&m.id.root.to_string_lossy())
        ));
        out.push_str(&format!("origin = {}\n", toml_str(&m.id.origin)));
        let answer = match m.answer {
            Answer::Always => "always",
            Answer::Never => "never",
        };
        out.push_str(&format!("answer = \"{answer}\"\n"));
        if m.answer == Answer::Always {
            out.push_str(&format!("reads = {}\n", toml_list(&m.reads)));
            out.push_str(&format!("hosts = {}\n", toml_list(&m.hosts)));
        }
        out.push_str(&format!("date = {}\n", toml_str(&m.date)));
    }
    out
}

/// `["a", "b"]`.
fn toml_list(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|s| toml_str(s)).collect();
    format!("[{}]", items.join(", "))
}

impl StateFile {
    /// Replace the entry of `m`'s identity, or add `m`.
    pub fn upsert(&mut self, m: Remembered) {
        match self.entries.iter_mut().find(|x| x.id == m.id) {
            Some(x) => *x = m,
            None => self.entries.push(m),
        }
    }
}

/// The largest state file read (P §9.10 Read).
pub const MAX_STATE_BYTES: u64 = 1 << 20;

/// What reading the state file gave (D252).
#[derive(Debug, PartialEq, Eq)]
pub enum StateLoad {
    /// No file: no entries.
    Missing,
    Read(StateFile),
    /// Not read: no entries, one `config` warning with the reason, and the
    /// file is not overwritten in this run.
    Ignored(String),
}

/// What the read rules look at, from `symlink_metadata` (the entry itself).
#[derive(Clone, Copy, Debug)]
pub struct FileFacts {
    pub symlink: bool,
    pub regular: bool,
    pub owner: Owner,
    pub len: u64,
    /// The permission bits (unix; elsewhere 0o600).
    pub mode: u32,
}

/// The read rules (P §9.10 Read, §6.4, D252, D276): not a symbolic link,
/// a regular file, owned by the current user (root's file too is refused,
/// O7), writable by no one else, at most [`MAX_STATE_BYTES`].
pub fn acceptable(f: FileFacts) -> Result<(), &'static str> {
    if f.symlink {
        Err("a symbolic link")
    } else if !f.regular {
        Err("not a regular file")
    } else if f.owner != Owner::CurrentUser {
        Err("not owned by the current user")
    } else if loose(f.mode) {
        Err("writable by group or others")
    } else if f.len > MAX_STATE_BYTES {
        Err("larger than 1 MiB")
    } else {
        Ok(())
    }
}

/// A group- or other-write bit (D276).
fn loose(mode: u32) -> bool {
    mode & 0o022 != 0
}

/// [`FileFacts`] of the directory entry's own metadata (`lstat`).
fn facts(m: &std::fs::Metadata) -> FileFacts {
    #[cfg(unix)]
    let owner = {
        use std::os::unix::fs::MetadataExt;
        Owner::of_uid(m.uid(), rustix::process::geteuid().as_raw())
    };
    #[cfg(not(unix))]
    let owner = Owner::CurrentUser;
    #[cfg(unix)]
    let mode = std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o7777;
    #[cfg(not(unix))]
    let mode = 0o600;
    FileFacts {
        symlink: m.file_type().is_symlink(),
        regular: m.is_file(),
        owner,
        len: m.len(),
        mode,
    }
}

/// The state file at `path` under the read rules: its directory writable
/// by no one else (D276; also when the file is missing, so that no answer
/// is written there), lstat, [`acceptable`], open, the handle's dev/ino
/// equal to the lstat's (no swap in between), its owner, at most
/// [`MAX_STATE_BYTES`] read, [`parse`]. Never follows a symbolic link;
/// never writes.
pub fn read(path: &Path) -> StateLoad {
    match read_text(path) {
        Ok(None) => StateLoad::Missing,
        Ok(Some(text)) => parse(&text).map_or_else(StateLoad::Ignored, StateLoad::Read),
        Err(reason) => StateLoad::Ignored(reason),
    }
}

/// The file's text under the read rules; `None` when it is missing.
fn read_text(path: &Path) -> Result<Option<String>, String> {
    use std::io::{ErrorKind, Read};
    #[cfg(unix)]
    if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir).map(|m| m.permissions().mode());
        if mode.is_ok_and(loose) {
            return Err("in a directory writable by group or others".to_string());
        }
    }
    let lst = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.kind().to_string()),
    };
    acceptable(facts(&lst))?;
    let file = std::fs::File::open(path).map_err(|e| e.kind().to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = file.metadata().map_err(|e| e.kind().to_string())?;
        if (m.dev(), m.ino()) != (lst.dev(), lst.ino()) {
            return Err("replaced while reading".to_string());
        }
    }
    if crate::config::owner_of(&file) != Owner::CurrentUser {
        return Err("not owned by the current user".to_string());
    }
    let mut text = String::new();
    file.take(MAX_STATE_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| match e.kind() {
            ErrorKind::InvalidData => "not UTF-8 text".to_string(),
            k => k.to_string(),
        })?;
    if text.len() as u64 > MAX_STATE_BYTES {
        return Err("larger than 1 MiB".to_string());
    }
    Ok(Some(text))
}

/// The point of [`write_staged`] its hook sees (a test seam for faults).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The temp file is written and synced; the rename comes next.
    BeforeRename,
}

/// Write `file` to `path` atomically (D253): see [`write_staged`].
pub fn write(path: &Path, file: &StateFile) -> std::io::Result<()> {
    write_staged(path, &render(file), |_| Ok(()))
}

/// Write `text` to `path` atomically (D253): the parent is created with
/// mode 0700 when missing, `{file}.tmp-{pid}` is created new with mode
/// 0600, written, synced, `hook(Stage::BeforeRename)` runs, and the temp
/// file is renamed over `path`. On any error the temp file is removed and
/// `path` keeps its old bytes. No lock: the last rename wins.
pub fn write_staged(
    path: &Path,
    text: &str,
    hook: impl Fn(Stage) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::io::Write;
    let Some(name) = path.file_name() else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let mut dir = std::fs::DirBuilder::new();
        dir.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
        dir.create(parent)?;
    }
    let mut temp_name = name.to_os_string();
    temp_name.push(format!(".tmp-{}", std::process::id()));
    let temp = path.with_file_name(temp_name);
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    // Nothing to remove when this fails: the temp file is not ours.
    let mut f = open.open(&temp)?;
    let written = f.write_all(text.as_bytes()).and_then(|()| f.sync_all());
    drop(f);
    let done = written
        .and_then(|()| hook(Stage::BeforeRename))
        .and_then(|()| std::fs::rename(&temp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    done
}

/// Delete the state file (`state prune` when no entry is left).
pub fn remove_file(path: &Path) -> std::io::Result<()> {
    std::fs::remove_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::tests::TRICKY_ROOTS;
    use pin_core::policy::remote_gate::{Answer, Identity};

    fn remembered(answer: Answer, root: &str, origin: &str, hosts: &[&str]) -> Remembered {
        let always = answer == Answer::Always;
        let list = |v: Vec<String>| if always { v } else { vec![] };
        Remembered {
            id: Identity::new(root.into(), origin.to_string()).unwrap(),
            answer,
            reads: list(vec!["own-path-api".to_string()]),
            hosts: list(hosts.iter().map(|h| h.to_string()).collect()),
            date: "2026-11-21".to_string(),
        }
    }

    /// TRICKY roots, alternately `always` and `never`, a `never` without
    /// origin; not sorted.
    fn tricky_file() -> StateFile {
        let mut entries: Vec<Remembered> = TRICKY_ROOTS
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let answer = if i % 2 == 0 {
                    Answer::Always
                } else {
                    Answer::Never
                };
                let hosts = ["gitlab.example.com", "h2.example:8443"];
                remembered(answer, r, "gitlab.example.com/g/a", &hosts)
            })
            .collect();
        entries.push(remembered(Answer::Never, "/home/u/loose", "", &[]));
        entries.push(remembered(
            Answer::Always,
            "/home/u/b",
            "gitlab.example.com:8443/g/b",
            &["gitlab.example.com:8443"],
        ));
        StateFile { entries }
    }

    #[test]
    fn state_round_trip() {
        let f = tricky_file();
        let mut want = f.clone();
        want.entries.sort_by(|a, b| a.id.cmp(&b.id));
        assert_ne!(f, want, "the fixture must start unsorted");
        let text = render(&f);
        let back = parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(back, want, "{text}");
        assert_eq!(render(&back), text);
        // Subsets of the fixture too (one entry, none).
        for n in [0, 1, 2] {
            let part = StateFile {
                entries: want.entries[..n].to_vec(),
            };
            assert_eq!(parse(&render(&part)), Ok(part.clone()), "{n}");
        }
    }

    /// §13.3 P-order (M-R.T34): the rendered file is the same for every
    /// insertion order (all 120 orders of five entries).
    #[test]
    fn state_order_invariant() {
        let base = tricky_file().entries;
        let first = &base[..5];
        let mut want = first.to_vec();
        want.sort_by(|a, b| a.id.cmp(&b.id));
        let text = render(&StateFile { entries: want });
        for order in orders(first.len()) {
            let entries = order.iter().map(|&i| first[i].clone()).collect();
            assert_eq!(render(&StateFile { entries }), text, "{order:?}");
        }
    }

    /// Every order of `0..n`.
    fn orders(n: usize) -> Vec<Vec<usize>> {
        if n == 0 {
            return vec![Vec::new()];
        }
        let mut out = Vec::new();
        for rest in orders(n - 1) {
            for at in 0..=rest.len() {
                let mut p = rest.clone();
                p.insert(at, n - 1);
                out.push(p);
            }
        }
        out
    }

    #[test]
    fn state_render_format() {
        let f = StateFile {
            entries: vec![
                remembered(
                    Answer::Never,
                    "/home/u/projects/stranger",
                    "gitlab.com/someone/stranger",
                    &[],
                ),
                remembered(
                    Answer::Always,
                    "/home/u/projects/app",
                    "gitlab.example.com/group/app",
                    &["gitlab.example.com"],
                ),
            ],
        };
        let want = "# Written by pin-toolkit (repo-remote-reads mode = \"ask-once\").\n\
            # Delete an entry, or this file, to be asked again.\n\
            version = 1\n\
            \n\
            [[repository]]\n\
            root = \"/home/u/projects/app\"\n\
            origin = \"gitlab.example.com/group/app\"\n\
            answer = \"always\"\n\
            reads = [\"own-path-api\"]\n\
            hosts = [\"gitlab.example.com\"]\n\
            date = \"2026-11-21\"\n\
            \n\
            [[repository]]\n\
            root = \"/home/u/projects/stranger\"\n\
            origin = \"gitlab.com/someone/stranger\"\n\
            answer = \"never\"\n\
            date = \"2026-11-21\"\n";
        assert_eq!(render(&f), want);
    }

    const HEAD: &str = "version = 1\n[[repository]]\n";
    const ALWAYS: &str = "root = \"/home/u/a\"\norigin = \"gitlab.example.com/g/a\"\n\
        answer = \"always\"\nreads = [\"own-path-api\"]\nhosts = [\"gitlab.example.com\"]\n\
        date = \"2026-11-21\"\n";

    #[test]
    fn state_rejects() {
        let valid = format!("{HEAD}{ALWAYS}");
        assert!(parse(&valid).is_ok(), "the base row must parse");
        let rows: &[(&str, String, &str)] = &[
            (
                "version 2",
                valid.replace("version = 1", "version = 2"),
                "version",
            ),
            ("no version", valid.replace("version = 1\n", ""), "version"),
            (
                "answer maybe",
                valid.replace("\"always\"", "\"maybe\""),
                "unknown variant",
            ),
            (
                "unknown key",
                format!("{valid}colour = \"red\"\n"),
                "colour",
            ),
            ("unknown top key", format!("extra = 1\n{valid}"), "extra"),
            (
                "origin with @",
                valid.replace(
                    "\"gitlab.example.com/g/a\"",
                    "\"u:tok@gitlab.example.com/g/a\"",
                ),
                "invalid entry 0 (origin)",
            ),
            (
                "relative root",
                valid.replace("/home/u/a", "home/u/a"),
                "invalid entry 0 (root)",
            ),
            (
                "duplicate identity",
                format!("{valid}[[repository]]\n{ALWAYS}"),
                "invalid entry 1 (duplicate root and origin)",
            ),
            (
                "never with reads",
                valid.replace("\"always\"", "\"never\""),
                "invalid entry 0 (reads or hosts on a never answer)",
            ),
            (
                "unknown read",
                valid.replace("[\"own-path-api\"]", "[\"own-path-ap\"]"),
                "invalid entry 0 (reads[0])",
            ),
            (
                "control character in a host",
                valid.replace("[\"gitlab.example.com\"]", "[\"h\\u001b.example\"]"),
                "invalid entry 0 (hosts[0])",
            ),
            (
                "invalid host",
                valid.replace("[\"gitlab.example.com\"]", "[\"a b\"]"),
                "invalid entry 0 (hosts[0])",
            ),
            (
                "always with hosts = []",
                valid.replace("[\"gitlab.example.com\"]", "[]"),
                "invalid entry 0 (hosts: empty)",
            ),
            (
                "always without reads",
                valid.replace("reads = [\"own-path-api\"]\n", ""),
                "invalid entry 0 (reads: empty)",
            ),
            (
                "bad date",
                valid.replace("2026-11-21", "2026-1-1"),
                "invalid entry 0 (date)",
            ),
            ("not TOML", format!("{valid}root = \n"), "line 9"),
            (
                "raw control character",
                valid.replace("/home/u/a", "/home/u/\u{1b}a"),
                "line 3",
            ),
        ];
        for (what, text, want) in rows {
            let reason = parse(text).expect_err(what);
            assert!(reason.contains(want), "{what}: {reason:?} lacks {want:?}");
            for secret in ["maybe", "own-path-ap", "tok", "\u{1b}", "red"] {
                assert!(
                    !reason.contains(secret),
                    "{what}: {reason:?} holds {secret:?}"
                );
            }
        }
    }

    #[test]
    fn upsert_replaces() {
        let mut f = StateFile::default();
        let a = remembered(
            Answer::Always,
            "/home/u/a",
            "gitlab.example.com/g/a",
            &["h1.example"],
        );
        f.upsert(a.clone());
        assert_eq!(f.entries, std::slice::from_ref(&a));
        // The same identity: replaced (growth, or always -> never).
        let grown = remembered(
            Answer::Always,
            "/home/u/a",
            "gitlab.example.com/g/a",
            &["h1.example", "h2.example"],
        );
        f.upsert(grown.clone());
        assert_eq!(f.entries, std::slice::from_ref(&grown));
        // Another origin at the same root, and another root: added.
        let other_origin = remembered(Answer::Never, "/home/u/a", "", &[]);
        let other_root = remembered(Answer::Never, "/home/u/b", "gitlab.example.com/g/a", &[]);
        f.upsert(other_origin.clone());
        f.upsert(other_root.clone());
        assert_eq!(f.entries, [grown, other_origin.clone(), other_root.clone()]);
        let never = remembered(Answer::Never, "/home/u/a", "gitlab.example.com/g/a", &[]);
        f.upsert(never.clone());
        assert_eq!(f.entries, [never, other_origin, other_root]);
    }

    #[test]
    fn acceptable_table() {
        let ok = FileFacts {
            symlink: false,
            regular: true,
            owner: Owner::CurrentUser,
            len: 10,
            mode: 0o600,
        };
        let rows: &[(&str, FileFacts, Result<(), &str>)] = &[
            ("regular", ok, Ok(())),
            ("empty", FileFacts { len: 0, ..ok }, Ok(())),
            (
                "1 MiB",
                FileFacts {
                    len: MAX_STATE_BYTES,
                    ..ok
                },
                Ok(()),
            ),
            (
                "1 MiB + 1",
                FileFacts {
                    len: MAX_STATE_BYTES + 1,
                    ..ok
                },
                Err("larger than 1 MiB"),
            ),
            (
                "symlink",
                FileFacts {
                    symlink: true,
                    regular: false,
                    ..ok
                },
                Err("a symbolic link"),
            ),
            (
                "symlink, foreign",
                FileFacts {
                    symlink: true,
                    regular: false,
                    owner: Owner::Other,
                    ..ok
                },
                Err("a symbolic link"),
            ),
            (
                "directory",
                FileFacts {
                    regular: false,
                    ..ok
                },
                Err("not a regular file"),
            ),
            (
                "another user's",
                FileFacts {
                    owner: Owner::Other,
                    ..ok
                },
                Err("not owned by the current user"),
            ),
            (
                "root's (O7)",
                FileFacts {
                    owner: Owner::Root,
                    ..ok
                },
                Err("not owned by the current user"),
            ),
        ];
        for (what, facts, want) in rows {
            assert_eq!(acceptable(*facts), *want, "{what}");
        }
        // T28a (L2, D276): a group- or other-write bit refuses the file.
        let loose = Err("writable by group or others");
        let modes = [
            (0o666, loose),
            (0o664, loose),
            (0o646, loose),
            (0o620, loose),
            (0o644, Ok(())),
            (0o640, Ok(())),
            (0o400, Ok(())),
        ];
        for (mode, want) in modes {
            let facts = FileFacts { mode, ..ok };
            assert_eq!(acceptable(facts), want, "mode {mode:o}");
        }
    }

    /// A fresh `$CARGO_MANIFEST_DIR/.tmp/<name>-<pid>/` (never /tmp),
    /// removed when dropped (M-R.T36, N9).
    pub(crate) struct Scratch(std::path::PathBuf);

    impl std::ops::Deref for Scratch {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl AsRef<Path> for Scratch {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::Permissions::from_mode(0o700);
            let _ = std::fs::set_permissions(&self.0, mode);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn scratch(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        Scratch(dir)
    }

    /// A file with mode 0600, whatever the umask is: the read rules refuse
    /// a group- or other-writable file (D276).
    fn private_write(path: &Path, text: impl AsRef<[u8]>) {
        std::fs::write(path, text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }

    #[test]
    fn read_rules() {
        let dir = scratch("state-read-rules");
        let valid = format!("{HEAD}{ALWAYS}");
        let want = parse(&valid).unwrap();
        let file = dir.join("remote-reads.toml");

        assert_eq!(read(&file), StateLoad::Missing, "missing");

        private_write(&file, &valid);
        assert_eq!(read(&file), StateLoad::Read(want.clone()), "regular");

        // Exactly 1 MiB (a comment pads it) is read; one byte more is not.
        let pad = MAX_STATE_BYTES as usize - valid.len() - 2;
        let full = format!("{valid}#{}\n", "x".repeat(pad));
        assert_eq!(full.len() as u64, MAX_STATE_BYTES);
        private_write(&file, &full);
        assert_eq!(read(&file), StateLoad::Read(want.clone()), "1 MiB");
        private_write(&file, format!("{full}#"));
        let large = StateLoad::Ignored("larger than 1 MiB".to_string());
        assert_eq!(read(&file), large, "1 MiB + 1");

        private_write(&file, "version = 1\n[[repository]]\nroot = \n");
        match read(&file) {
            StateLoad::Ignored(r) => assert!(r.contains("line 3"), "{r}"),
            other => panic!("unparsable: {other:?}"),
        }

        let sub = dir.join("a-directory");
        std::fs::create_dir(&sub).unwrap();
        let not_regular = StateLoad::Ignored("not a regular file".to_string());
        assert_eq!(read(&sub), not_regular, "directory");

        #[cfg(unix)]
        {
            let real = dir.join("real.toml");
            private_write(&real, &valid);
            let link = dir.join("link.toml");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            let symlink = StateLoad::Ignored("a symbolic link".to_string());
            assert_eq!(read(&link), symlink, "symlink to a valid file");
            assert_eq!(read(&real), StateLoad::Read(want), "its target");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T28a (L2, D276): a file or a directory with a group- or
    /// other-write bit is ignored, the directory also when the file is
    /// missing; 0o700 and 0o755 directories are read.
    #[cfg(unix)]
    #[test]
    fn read_rules_loose_mode() {
        use std::os::unix::fs::PermissionsExt;
        let chmod = |p: &Path, m: u32| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        };
        let dir = scratch("state-read-loose");
        let sub = dir.join("pin-toolkit");
        std::fs::create_dir(&sub).unwrap();
        let file = sub.join("remote-reads.toml");
        let valid = format!("{HEAD}{ALWAYS}");
        let want = StateLoad::Read(parse(&valid).unwrap());
        std::fs::write(&file, &valid).unwrap();
        let loose_file = StateLoad::Ignored("writable by group or others".to_string());
        let loose_dir = || StateLoad::Ignored("in a directory writable by group or others".into());
        for d in [0o700, 0o755] {
            chmod(&sub, d);
            chmod(&file, 0o600);
            assert_eq!(read(&file), want, "dir {d:o}, file 0600");
            chmod(&file, 0o644);
            assert_eq!(read(&file), want, "dir {d:o}, file 0644");
            for m in [0o666, 0o664] {
                chmod(&file, m);
                assert_eq!(read(&file), loose_file, "dir {d:o}, file {m:o}");
            }
        }
        chmod(&file, 0o600);
        for d in [0o777, 0o775] {
            chmod(&sub, d);
            assert_eq!(read(&file), loose_dir(), "dir {d:o}, file 0600");
        }
        std::fs::remove_file(&file).unwrap();
        for d in [0o777, 0o775] {
            chmod(&sub, d);
            assert_eq!(read(&file), loose_dir(), "dir {d:o}, no file");
        }
        chmod(&sub, 0o700);
        assert_eq!(read(&file), StateLoad::Missing, "dir 0700, no file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T28a (L4, D278; guard): the temp file is created new: a planted
    /// `{file}.tmp-{pid}` symlink is not followed, the write errs, and
    /// the link, its target and the state file keep their bytes.
    #[cfg(unix)]
    #[test]
    fn write_refuses_existing_temp() {
        let dir = scratch("state-write-temp");
        let path = dir.join("remote-reads.toml");
        std::fs::write(&path, "old bytes\n").unwrap();
        let sentinel = dir.join("sentinel");
        std::fs::write(&sentinel, "sentinel\n").unwrap();
        let temp = dir.join(format!("remote-reads.toml.tmp-{}", std::process::id()));
        std::os::unix::fs::symlink(&sentinel, &temp).unwrap();
        assert!(write(&path, &tricky_file()).is_err());
        assert_eq!(std::fs::read_to_string(&sentinel).unwrap(), "sentinel\n");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old bytes\n");
        let link = std::fs::symlink_metadata(&temp).unwrap();
        assert!(link.file_type().is_symlink(), "the planted link stays");
        assert_eq!(std::fs::read_link(&temp).unwrap(), sentinel);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The names in `dir` that look like a temp file of [`write_staged`].
    fn temp_files(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp-"))
            .collect()
    }

    #[cfg(unix)]
    fn mode(p: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn write_atomic() {
        let dir = scratch("state-write-atomic");
        let parent = dir.join("pin-toolkit");
        let path = parent.join("remote-reads.toml");
        let first = tricky_file();
        write(&path, &first).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render(&first));
        let sorted = parse(&render(&first)).unwrap();
        assert_eq!(read(&path), StateLoad::Read(sorted), "read back");
        #[cfg(unix)]
        {
            assert_eq!(mode(&path), 0o600, "file mode");
            assert_eq!(mode(&parent), 0o700, "new directory mode");
        }
        assert_eq!(temp_files(&parent), Vec::<String>::new(), "temp left");

        // A rewrite replaces the bytes, and the file is 0600 again.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let loose = std::fs::Permissions::from_mode(0o644);
            std::fs::set_permissions(&path, loose).unwrap();
        }
        let mut second = first.clone();
        second.entries.truncate(1);
        write(&path, &second).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), render(&second));
        #[cfg(unix)]
        assert_eq!(mode(&path), 0o600, "rewritten file mode");
        assert_eq!(temp_files(&parent), Vec::<String>::new(), "temp left");

        remove_file(&path).unwrap();
        assert!(!path.exists(), "removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_fault_keeps_old() {
        let dir = scratch("state-write-fault");
        let path = dir.join("remote-reads.toml");
        std::fs::write(&path, "old bytes\n").unwrap();
        let seen = std::cell::Cell::new(None);
        let fault = |s: Stage| {
            seen.set(Some(s));
            // The temp file holds the whole new text before the rename.
            let temps = temp_files(&dir);
            assert_eq!(temps.len(), 1, "{temps:?}");
            let staged = std::fs::read_to_string(dir.join(&temps[0])).unwrap();
            assert_eq!(staged, "new bytes\n");
            Err(std::io::Error::other("planted fault"))
        };
        let err = write_staged(&path, "new bytes\n", fault).unwrap_err();
        assert_eq!(err.to_string(), "planted fault");
        assert_eq!(seen.get(), Some(Stage::BeforeRename));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old bytes\n");
        assert_eq!(temp_files(&dir), Vec::<String>::new(), "temp left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Restores `0o755` on drop, also when an assertion panics (the
    /// pattern of `tests/support::Locked`).
    #[cfg(unix)]
    struct Locked(std::path::PathBuf);

    #[cfg(unix)]
    impl Drop for Locked {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let open = std::fs::Permissions::from_mode(0o755);
            let _ = std::fs::set_permissions(&self.0, open);
        }
    }

    #[cfg(unix)]
    #[test]
    fn write_readonly_dir_errs() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("state-write-readonly");
        let path = dir.join("remote-reads.toml");
        std::fs::write(&path, "old bytes\n").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let locked = Locked(dir.to_path_buf());
        if std::fs::File::create(dir.join("probe")).is_ok() {
            eprintln!("skipped: permissions do not apply (running as root?)");
        } else {
            assert!(write(&path, &tricky_file()).is_err(), "0o500 directory");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "old bytes\n");
        }
        drop(locked);
        assert_eq!(temp_files(&dir), Vec::<String>::new(), "temp left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
