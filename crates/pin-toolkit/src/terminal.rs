//! The terminal seam of the remote-read gate (P §9.10 "Interactive",
//! "Prompt"; D246, D261, D264): the one reader of stdin, and the writer
//! of the prompt and the hint, which go live to stderr and never through
//! `Output` or the diagnostics. A run without a terminal object uses
//! [`NoTerminal`]; only the binary's real process uses [`StdTerminal`].

use std::fmt::Debug;

use pin_core::policy::remote_gate::{RemoteRead, Reply, parse_reply};

/// The gate's view of the user's terminal.
pub trait Terminal: Debug + Send + Sync {
    /// Whether stdin is a terminal.
    fn stdin_is_terminal(&self) -> bool;
    /// Whether stderr is a terminal.
    fn stderr_is_terminal(&self) -> bool;
    /// One line from stdin; `None` at end of input (a read error counts
    /// as end of input).
    fn read_line(&self) -> Option<String>;
    /// Write `text` to stderr as it is and flush; the caller escapes it.
    fn write(&self, text: &str);
}

/// The process's real stdin and stderr.
#[derive(Clone, Copy, Debug, Default)]
pub struct StdTerminal;

impl Terminal for StdTerminal {
    fn stdin_is_terminal(&self) -> bool {
        use std::io::IsTerminal;
        std::io::stdin().is_terminal()
    }

    fn stderr_is_terminal(&self) -> bool {
        use std::io::IsTerminal;
        std::io::stderr().is_terminal()
    }

    fn read_line(&self) -> Option<String> {
        use std::io::BufRead;
        let mut line = String::new();
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line),
        }
    }

    fn write(&self, text: &str) {
        use std::io::Write;
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(text.as_bytes());
        let _ = err.flush();
    }
}

/// No terminal: neither stream is one, input ends at once, and writes go
/// nowhere. So no test and no library caller ever prompts.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoTerminal;

impl Terminal for NoTerminal {
    fn stdin_is_terminal(&self) -> bool {
        false
    }

    fn stderr_is_terminal(&self) -> bool {
        false
    }

    fn read_line(&self) -> Option<String> {
        None
    }

    fn write(&self, _text: &str) {}
}

/// What the prompt shows about one project's request. The texts are raw;
/// [`prompt_text`] escapes them once (D273).
#[derive(Clone, Copy, Debug)]
pub struct PromptView<'a> {
    /// The project's display name.
    pub display: &'a str,
    /// The identity's origin, `""` for a project without one.
    pub origin: &'a str,
    /// The identity's root.
    pub root: &'a str,
    /// The repository file that turns the reads on.
    pub file: &'a str,
    /// The widened switches, in the table's order.
    pub reads: &'a [&'static RemoteRead],
    /// The hosts the reads may contact, each with whether a token is
    /// bound to it.
    pub hosts: &'a [(String, bool)],
}

/// The prompt's body lines and its last line (no newline, one trailing
/// space), each `pin-toolkit: ` and the escaped text (P §9.10 "Prompt").
/// `once` (`ask-once`) offers `always` and `never` too.
pub fn prompt_text(p: &PromptView, once: bool) -> (String, String) {
    let line = |text: &str| format!("pin-toolkit: {}", pin_core::term::escape(text));
    let (display, root, file) = (p.display, p.root, p.file);
    let id = if p.origin.is_empty() {
        format!("{root}, no origin")
    } else {
        format!("{} at {root}", p.origin)
    };
    let mut body = line(&format!(
        "repository {display} ({id}) turns on remote reads in {file}:"
    ));
    body.push('\n');
    for r in p.reads {
        body += &line(&format!("  {:<14} {}", r.name, r.prompt));
        body.push('\n');
    }
    let hosts: Vec<String> = (p.hosts.iter())
        .map(|(h, token)| {
            format!(
                "{h} ({})",
                if *token {
                    "with your token"
                } else {
                    "anonymous"
                }
            )
        })
        .collect();
    body += &line(&format!("they may contact: {}", hosts.join(", ")));
    body.push('\n');
    let last = if once {
        "allow? [y]es this run, [a]lways, [n]o this run, ne[v]er (default: no): "
    } else {
        "allow for this run? [y/N]: "
    };
    (body, line(last))
}

/// Ask the user about `p` on `t` (D261): write the body and the last line,
/// read one line; an unknown reply repeats the last line, at most three
/// times, then the answer is no. End of input is no (and ends the line).
pub fn ask(t: &dyn Terminal, p: &PromptView, once: bool) -> Reply {
    let (body, last) = prompt_text(p, once);
    t.write(&body);
    for _ in 0..4 {
        t.write(&last);
        let Some(reply) = t.read_line() else {
            t.write("\n");
            return Reply::No;
        };
        if let Some(r) = parse_reply(&reply, once) {
            return r;
        }
    }
    Reply::No
}

/// A scripted terminal for unit tests: both streams are terminals, the
/// replies come from a list, and every write is kept.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct Scripted {
    lines: std::sync::Mutex<std::collections::VecDeque<String>>,
    written: std::sync::Mutex<String>,
}

#[cfg(test)]
impl Scripted {
    /// A terminal whose user types `lines`, then ends the input.
    pub(crate) fn new(lines: &[&str]) -> Self {
        let lines = lines.iter().map(|l| format!("{l}\n")).collect();
        Scripted {
            lines: std::sync::Mutex::new(lines),
            written: Default::default(),
        }
    }

    /// Everything written so far.
    pub(crate) fn written(&self) -> String {
        self.written.lock().unwrap().clone()
    }

    /// The replies not read yet.
    pub(crate) fn unread(&self) -> usize {
        self.lines.lock().unwrap().len()
    }
}

#[cfg(test)]
impl Terminal for Scripted {
    fn stdin_is_terminal(&self) -> bool {
        true
    }

    fn stderr_is_terminal(&self) -> bool {
        true
    }

    fn read_line(&self) -> Option<String> {
        self.lines.lock().unwrap().pop_front()
    }

    fn write(&self, text: &str) {
        self.written.lock().unwrap().push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pin_core::policy::remote_gate::REMOTE_READ_SWITCHES;

    fn reads() -> Vec<&'static RemoteRead> {
        REMOTE_READ_SWITCHES.iter().collect()
    }

    fn hosts() -> Vec<(String, bool)> {
        vec![
            ("gitlab.example.com".to_string(), true),
            ("gitlab.com".to_string(), false),
        ]
    }

    fn view<'a>(
        display: &'a str,
        origin: &'a str,
        reads: &'a [&'static RemoteRead],
        hosts: &'a [(String, bool)],
    ) -> PromptView<'a> {
        PromptView {
            display,
            origin,
            root: "/home/u/projects/app",
            file: "/home/u/projects/app/.pin-toolkit.toml",
            reads,
            hosts,
        }
    }

    const ONCE_LAST: &str =
        "pin-toolkit: allow? [y]es this run, [a]lways, [n]o this run, ne[v]er (default: no): ";
    const ASK_LAST: &str = "pin-toolkit: allow for this run? [y/N]: ";

    #[test]
    fn prompt_text_golden() {
        let (reads, hosts) = (reads(), hosts());
        let p = view("app", "gitlab.example.com/group/app", &reads, &hosts);
        let body = "\
pin-toolkit: repository app (gitlab.example.com/group/app at /home/u/projects/app) turns on remote reads in /home/u/projects/app/.pin-toolkit.toml:
pin-toolkit:   own-path-api   ask the GitLab projects API for this project's registry path
pin-toolkit:   api-includes   read included files of other projects through the GitLab Files API
pin-toolkit:   api-sources    read \"sources\" URL entries
pin-toolkit:   check-upstream ask GitLab first for branch includes that have a local copy
pin-toolkit: they may contact: gitlab.example.com (with your token), gitlab.com (anonymous)
";
        assert_eq!(
            prompt_text(&p, true),
            (body.to_string(), ONCE_LAST.to_string())
        );
        assert_eq!(
            prompt_text(&p, false),
            (body.to_string(), ASK_LAST.to_string())
        );

        let loose = view("loose", "", &reads, &hosts[..1]);
        let body = "\
pin-toolkit: repository loose (/home/u/projects/app, no origin) turns on remote reads in /home/u/projects/app/.pin-toolkit.toml:
pin-toolkit:   own-path-api   ask the GitLab projects API for this project's registry path
pin-toolkit:   api-includes   read included files of other projects through the GitLab Files API
pin-toolkit:   api-sources    read \"sources\" URL entries
pin-toolkit:   check-upstream ask GitLab first for branch includes that have a local copy
pin-toolkit: they may contact: gitlab.example.com (with your token)
";
        assert_eq!(
            prompt_text(&loose, false),
            (body.to_string(), ASK_LAST.to_string())
        );
    }

    #[test]
    fn ask_replies() {
        let (reads, hosts) = (reads(), hosts());
        let p = view("app", "gitlab.example.com/group/app", &reads, &hosts);
        let rows: &[(&[&str], bool, Reply)] = &[
            (&["y"], true, Reply::Yes),
            (&[" A "], true, Reply::Always),
            (&["never"], true, Reply::Never),
            (&["n"], true, Reply::No),
            (&[""], true, Reply::No),
            (&["YES"], false, Reply::Yes),
            // `a` is no reply under `ask`: the last line is repeated.
            (&["a", "y"], false, Reply::Yes),
            (&["x", "v"], true, Reply::Never),
        ];
        for (lines, once, want) in rows {
            let t = Scripted::new(lines);
            assert_eq!(ask(&t, &p, *once), *want, "{lines:?} once={once}");
            let last = if *once { ONCE_LAST } else { ASK_LAST };
            assert_eq!(t.written().matches(last).count(), lines.len(), "{lines:?}");
        }
    }

    #[test]
    fn ask_repeats_three_times() {
        let (reads, hosts) = (reads(), hosts());
        let p = view("app", "gitlab.example.com/group/app", &reads, &hosts);
        let t = Scripted::new(&["x", "x", "x", "x", "y"]);
        assert_eq!(ask(&t, &p, true), Reply::No);
        let (body, last) = prompt_text(&p, true);
        assert_eq!(t.written(), format!("{body}{}", last.repeat(4)));
        assert_eq!(t.unread(), 1, "the fifth line is not read");
    }

    #[test]
    fn eof_is_no() {
        let (reads, hosts) = (reads(), hosts());
        let p = view("app", "gitlab.example.com/group/app", &reads, &hosts);
        let (body, last) = prompt_text(&p, false);
        let t = Scripted::new(&[]);
        assert_eq!(ask(&t, &p, false), Reply::No);
        assert_eq!(t.written(), format!("{body}{last}\n"));

        let t = Scripted::new(&["x"]);
        assert_eq!(ask(&t, &p, true), Reply::No);
        let (body, last) = prompt_text(&p, true);
        assert_eq!(t.written(), format!("{body}{last}{last}\n"));

        assert_eq!(ask(&NoTerminal, &p, true), Reply::No);
        assert!(!NoTerminal.stdin_is_terminal() && !NoTerminal.stderr_is_terminal());
    }

    #[test]
    fn prompt_escapes() {
        let (reads, hosts) = (reads(), hosts());
        let p = view(
            "app\u{1b}[31m",
            "gitlab.example.com/group/app",
            &reads,
            &hosts,
        );
        let t = Scripted::new(&["n"]);
        assert_eq!(ask(&t, &p, true), Reply::No);
        let written = t.written();
        assert!(written.contains("repository app\\u{1b}[31m ("), "{written}");
        assert!(!written.contains('\u{1b}'), "{written:?}");
    }
}
