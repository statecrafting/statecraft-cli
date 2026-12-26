//! Panes (spec 194 sections 3.1 to 3.3): `tmux` sessions a person started
//! with `pane start`. `tmux` holds the only state. Each pane's session carries
//! its id, project, tool and mode as options of its own, and a session without
//! an id is not a pane.
//!
//! Every value is one element of an argument vector. `tmux` itself reads
//! three things out of an argument: a last `;` ends the command, a name or a
//! start directory is a format in which `#(...)` runs a program, and an option set
//! with `-F` is one too. [`argument`] and [`literal`] keep the first two off
//! what a person gave, and only this module's own text takes the third.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// How long a started pane may take to be listed, and a stopped one to go.
pub const WITHIN: Duration = Duration::from_secs(5);

/// Between one question to `tmux` and the next.
const AGAIN: Duration = Duration::from_millis(50);

/// `tmux`'s words when the server ended under the question.
const ENDING: &str = "server exited unexpectedly";

/// The script the pane's shell runs. It executes its own arguments, so
/// nothing given is read as shell text.
const EXEC: &str = r#"exec "$0" "$@""#;

/// One line for each `tmux` pane. The session's name is last: a person can
/// rename it, and it may then hold a space.
const FORMAT: &str = "#{@statecraft_pane} #{@statecraft_tool} #{@statecraft_mode} \
     #{@statecraft_root} #{@statecraft_at} #{pane_id} #{pane_dead} #{session_id} \
     #{session_created} #{session_activity} #{window_activity} #{session_attached} \
     #{session_name}";

/// A pane, as `tmux` answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    /// The id `pane start` gave it.
    pub id: String,
    /// The session's name.
    pub name: String,
    /// The registered project it was started in.
    pub root: PathBuf,
    /// The tool, by the word it was started with.
    pub tool: String,
    /// Whether it was started with the tool's prompts off.
    pub bypass: bool,
    /// When it was started, Unix seconds.
    pub created: u64,
    /// The last input or output, Unix seconds.
    pub last_activity: u64,
    /// Whether the tool still runs.
    pub running: bool,
    /// Whether someone is attached.
    pub attached: bool,
    /// `tmux`'s own id of the session, which no other session has.
    session: String,
    /// `tmux`'s own id of the pane the tool was started in.
    at: String,
}

/// What to start.
#[derive(Debug, Clone)]
pub struct Start<'a> {
    /// A new id, [`is_id`].
    pub id: &'a str,
    /// The session's name, from [`name`]: letters, digits, `-` and `_`.
    pub name: &'a str,
    /// The registered project.
    pub root: &'a Path,
    /// The person's shell, from [`shell`].
    pub shell: &'a Path,
    /// The tool's word, of the same characters.
    pub tool: &'a str,
    /// Where the tool was found.
    pub program: &'a Path,
    /// The arguments that set its mode.
    pub args: &'a [&'a str],
    /// Whether those turn its prompts off.
    pub bypass: bool,
}

/// Why nothing was started, or why that is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStarted {
    /// The id, the name or the tool, as the text says, is none this module
    /// can read back. `tmux` was not asked.
    Invalid(&'static str),
    /// Another session has the name. Nothing was started.
    NameTaken,
    /// It was not listed in time, or `tmux` failed, as the text says.
    Unknown(String),
}

/// The person's `tmux`.
#[derive(Debug, Clone)]
pub struct Tmux {
    program: PathBuf,
    env: Vec<(OsString, OsString)>,
}

impl Tmux {
    /// The `tmux` at `program`, on the server the environment names.
    pub fn new(program: impl Into<PathBuf>) -> Tmux {
        Tmux {
            program: program.into(),
            env: Vec::new(),
        }
    }

    /// The same with `key` set to `value`, by which a test names a server of
    /// its own.
    #[must_use]
    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Tmux {
        self.env.push((key.into(), value.into()));
        self
    }

    /// `tmux <args>`, reading and writing UTF-8 whatever the locale: without
    /// one it would replace characters of a name.
    pub fn command<I: IntoIterator<Item = S>, S: AsRef<OsStr>>(&self, args: I) -> Command {
        let mut command = Command::new(&self.program);
        command.arg("-u").args(args);
        command.envs(self.env.iter().map(|(k, v)| (k, v)));
        command
    }

    fn run<I: IntoIterator<Item = S>, S: AsRef<OsStr>>(&self, args: I) -> Result<Output, String> {
        self.command(args)
            .output()
            .map_err(|e| format!("tmux did not run: {}", e.kind()))
    }

    /// Every pane, newest first. No server and no session mean no pane; any
    /// other failure is an error and never an empty list.
    pub fn list(&self) -> Result<Vec<Pane>, String> {
        let mut why = String::new();
        // A server that ends with its last session drops who asks just then.
        for _ in 0..10 {
            let out = self.run(["list-panes", "-a", "-F", FORMAT])?;
            if out.status.success() {
                return parse(&String::from_utf8_lossy(&out.stdout));
            }
            why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if no_session(&why) {
                return Ok(Vec::new());
            }
            if why != ENDING {
                break;
            }
            std::thread::sleep(AGAIN);
        }
        Err(format!("tmux list-panes: {why}"))
    }

    /// The pane whose id or full session name is exactly `target`.
    pub fn find(&self, target: &str) -> Result<Option<Pane>, String> {
        let panes = self.list()?;
        Ok(panes
            .into_iter()
            .find(|p| p.id == target || p.name == target))
    }

    /// Start one, and wait until it is listed under its id.
    pub fn start(&self, start: &Start<'_>) -> Result<Pane, NotStarted> {
        for (what, holds) in [
            ("id", is_id(start.id)),
            ("name", is_plain(start.name)),
            ("tool", is_plain(start.tool)),
        ] {
            if !holds {
                return Err(NotStarted::Invalid(what));
            }
        }
        let out = self.run(start_args(start)).map_err(NotStarted::Unknown)?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if why.starts_with("duplicate session:") {
                NotStarted::NameTaken
            } else {
                NotStarted::Unknown(format!("tmux new-session: {why}"))
            });
        }
        let mut last = "it was not listed".to_string();
        let listed = until(|| match self.find(start.id) {
            Ok(found) => found,
            Err(why) => {
                last = why;
                None
            }
        });
        listed.ok_or(NotStarted::Unknown(last))
    }

    /// The last `lines` lines of the pane's screen and what scrolled off it, as
    /// plain text. Empty lines below the last text are not counted.
    pub fn screen(&self, pane: &Pane, lines: usize) -> Result<Vec<String>, String> {
        let from = format!("-{lines}");
        let out = self.run(["capture-pane", "-p", "-J", "-t", &pane.at, "-S", &from])?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("tmux capture-pane: {why}"));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let all: Vec<String> = text
            .trim_end()
            .lines()
            .map(|l| l.chars().filter(|c| !c.is_control()).collect())
            .collect();
        Ok(all[all.len().saturating_sub(lines)..].to_vec())
    }

    /// The command that shows the pane in this terminal, for a caller to
    /// become.
    pub fn attach(&self, pane: &Pane) -> Command {
        self.command(["attach-session", "-t", &pane.session])
    }

    /// End the pane's session. `Ok(true)` once it is no longer listed.
    pub fn stop(&self, pane: &Pane) -> Result<bool, String> {
        let out = self.run(["kill-session", "-t", &pane.session])?;
        let mut last = None;
        let gone = until(|| match self.find(&pane.id) {
            Ok(None) => Some(()),
            Ok(Some(_)) => {
                last = None;
                None
            }
            Err(why) => {
                last = Some(why);
                None
            }
        });
        match (gone, last) {
            (Some(()), _) => Ok(true),
            (None, Some(why)) => Err(why),
            (None, None) if out.status.success() => Ok(false),
            (None, None) => Err(format!(
                "tmux kill-session: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
        }
    }
}

/// Ask until there is an answer or [`WITHIN`] has passed.
fn until<T>(mut ask: impl FnMut() -> Option<T>) -> Option<T> {
    let began = Instant::now();
    loop {
        if let Some(answer) = ask() {
            return Some(answer);
        }
        if began.elapsed() >= WITHIN {
            return None;
        }
        std::thread::sleep(AGAIN);
    }
}

/// `tmux`'s words when no server runs, and when one runs with no session.
fn no_session(why: &str) -> bool {
    why == "no current target"
        || why.starts_with("no server running on ")
        || (why.starts_with("error connecting to ") && why.ends_with("(No such file or directory)"))
}

fn start_args(start: &Start<'_>) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["new-session", "-d", "-s"].map(OsString::from).into();
    args.push(argument(&literal(OsStr::new(start.name))));
    args.push("-c".into());
    args.push(argument(&literal(start.root.as_os_str())));
    args.push("--".into());
    args.push(argument(start.shell.as_os_str()));
    args.extend(["-l", "-i", "-c", EXEC].map(OsString::from));
    args.push(argument(start.program.as_os_str()));
    args.extend(start.args.iter().map(|a| argument(OsStr::new(a))));
    let target = format!("={}:", start.name);
    let root = hex(start.root.as_os_str().as_bytes());
    for (flag, option, value) in [
        ("-t", "@statecraft_tool", start.tool),
        (
            "-t",
            "@statecraft_mode",
            if start.bypass { "bypass" } else { "ask" },
        ),
        ("-t", "@statecraft_root", &root),
        // The tmux pane the tool runs in, which a person may split.
        ("-Ft", "@statecraft_at", "#{pane_id}"),
        // Last: a session with an id has the rest.
        ("-t", "@statecraft_pane", start.id),
    ] {
        args.extend([";", "set-option", flag, &target, option].map(OsString::from));
        args.push(argument(OsStr::new(value)));
    }
    args
}

/// `arg` as `tmux` reads back unchanged: it takes a last `;` as the end of the
/// command, unless a backslash stands before it.
fn argument(arg: &OsStr) -> OsString {
    match arg.as_bytes().split_last() {
        Some((b';', body)) => OsString::from_vec([body, b"\\;"].concat()),
        _ => arg.to_os_string(),
    }
}

/// `text` as a format that says only itself: `##` is one `#`.
fn literal(text: &OsStr) -> OsString {
    let mut out = Vec::with_capacity(text.len());
    for b in text.as_bytes() {
        out.extend_from_slice(if *b == b'#' {
            b"##"
        } else {
            std::slice::from_ref(b)
        });
    }
    OsString::from_vec(out)
}

/// How many fields a `list-panes` line has. The last is the session's name,
/// which may hold spaces.
const FIELDS: usize = 13;

/// The panes in `list-panes` output, newest first. A whole line without one of
/// this product's ids is another session's and is passed over. Any other line
/// that does not parse makes the whole answer unreadable.
fn parse(text: &str) -> Result<Vec<Pane>, String> {
    let mut panes: Vec<Pane> = Vec::new();
    for line in text.lines().filter(|l| !is_anothers(l)) {
        let (pane, runs) =
            parse_line(line).ok_or("tmux list-panes: a pane's line was not understood")?;
        match panes.iter_mut().find(|p| p.session == pane.session) {
            Some(p) => {
                p.running |= runs;
                p.last_activity = p.last_activity.max(pane.last_activity);
            }
            None => panes.push(Pane {
                running: runs,
                ..pane
            }),
        }
    }
    panes.sort_by(|a, b| (b.created, &b.id).cmp(&(a.created, &a.id)));
    Ok(panes)
}

/// Whether a line has every field and no id of this product's in the first: the
/// option is unset, or something else set it.
fn is_anothers(line: &str) -> bool {
    line.splitn(FIELDS, ' ').count() == FIELDS && !line.split(' ').next().is_some_and(is_id)
}

/// The pane a line is of, and whether the line is of the `tmux` pane its tool
/// was started in, with the tool running.
fn parse_line(line: &str) -> Option<(Pane, bool)> {
    let fields: Vec<&str> = line.splitn(FIELDS, ' ').collect();
    let [
        id,
        tool,
        mode,
        root,
        at,
        here,
        dead,
        session,
        created,
        session_activity,
        window_activity,
        attached,
        name,
    ] = fields[..]
    else {
        return None;
    };
    let bypass = match mode {
        "ask" => false,
        "bypass" => true,
        _ => return None,
    };
    let activity = |s: &str| s.parse::<u64>().ok();
    let pane = Pane {
        id: Some(id).filter(|id| is_id(id))?.into(),
        name: name.into(),
        root: PathBuf::from(OsString::from_vec(unhex(root)?)),
        tool: Some(tool).filter(|t| !t.is_empty())?.into(),
        bypass,
        created: created.parse().ok()?,
        last_activity: activity(session_activity)?.max(activity(window_activity)?),
        running: false,
        attached: attached.parse::<u64>().ok()? > 0,
        session: Some(session).filter(|s| s.starts_with('$'))?.into(),
        at: at.into(),
    };
    Some((pane, at == here && dead != "1"))
}

/// Whether `id` has a pane id's form: a UUID in its canonical text, as a host
/// id has.
pub fn is_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(at, b)| match at {
            8 | 13 | 18 | 23 => b == b'-',
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

/// The session name: `sc-`, the project's directory name and `suffix`, each
/// reduced to ASCII letters, digits, `-` and `_`, and to 40 characters.
pub fn name(root: &Path, suffix: &str) -> String {
    let directory = root.file_name().unwrap_or_default().to_string_lossy();
    format!("sc-{}-{}", reduced(&directory), reduced(suffix))
}

fn reduced(text: &str) -> String {
    text.chars()
        .take(40)
        .map(|c| if plain(c) { c } else { '-' })
        .collect()
}

fn plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_')
}

fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.chars().all(plain)
}

/// The shell a pane starts: the person's `SHELL` where it reads [`EXEC`] as a
/// POSIX shell does, else `/bin/sh`.
pub fn shell(named: Option<&OsStr>) -> PathBuf {
    named
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .filter(|p| {
            let name = p.file_name().and_then(OsStr::to_str);
            matches!(name, Some("zsh" | "bash" | "sh" | "dash" | "ksh"))
        })
        .unwrap_or_else(|| "/bin/sh".into())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01234567-89ab-4def-8123-456789abcdef";

    fn line(edit: impl Fn(&mut Vec<&str>)) -> String {
        let mut fields = vec![
            ID, "tool", "ask", "2f77", "%3", "%3", "0", "$1", "10", "11", "12", "0", "sc-w-1",
        ];
        edit(&mut fields);
        fields.join(" ")
    }

    #[test]
    fn pane_lines_of_one_session_are_one_pane() {
        // A person split the window: the tool's own tmux pane says whether it
        // runs, and the later activity counts.
        let text = [
            line(|_| ()),
            line(|f| (f[5], f[10]) = ("%4", "40")),
            line(|f| (f[0], f[7], f[8], f[6]) = (ID, "$2", "20", "1")),
        ]
        .join("\n");
        let panes = parse(&text).unwrap();
        let seen: Vec<_> = panes
            .iter()
            .map(|p| (p.session.as_str(), p.running, p.last_activity))
            .collect();
        assert_eq!(seen, [("$2", false, 12), ("$1", true, 40)]);
        assert_eq!(panes[1].root, Path::new("/w"));

        // The tool's own pane is gone and another is left.
        let left = parse(&line(|f| f[5] = "%4")).unwrap();
        assert!(!left[0].running);
        let renamed = parse(&line(|f| f[12] = "my own name")).unwrap();
        assert_eq!(renamed[0].name, "my own name");
    }

    #[test]
    fn pane_list_skips_other_sessions_and_never_guesses_at_a_broken_line() {
        for id in [
            "",
            "0123",
            "two words",
            "01234567-89AB-4DEF-8123-456789ABCDEF",
            "0123456789ab-4def-8123-456789abcdef-",
        ] {
            let other = line(|f| f[0] = id);
            assert_eq!(parse(&other), Ok(vec![]), "{id}");
            let both = format!("{}\n{}", other.trim_end(), line(|_| ()));
            assert_eq!(parse(&both).unwrap().len(), 1, "{id}");
        }
        assert_eq!(parse(""), Ok(vec![]));
        assert!(parse("something else\n").is_err());
        for (at, wrong) in [
            (1, ""),
            (2, "auto"),
            (3, "2f7"),
            (3, ""),
            (7, "1"),
            (8, ""),
            (11, "yes"),
        ] {
            assert!(parse(&line(|f| f[at] = wrong)).is_err(), "{at} {wrong}");
        }
        assert!(parse(&line(|f| f.truncate(12))).is_err());
    }

    #[test]
    fn pane_server_that_does_not_run_is_told_from_one_that_cannot_be_read() {
        for why in [
            "no server running on /tmp/tmux-501/default",
            "error connecting to /tmp/tmux-501/default (No such file or directory)",
            "no current target",
        ] {
            assert!(no_session(why), "{why}");
        }
        for why in [
            "error connecting to /tmp/tmux-501/default (Permission denied)",
            ENDING,
            "",
        ] {
            assert!(!no_session(why), "{why}");
        }
    }

    #[test]
    fn pane_name_is_reduced_to_letters_digits_and_two_marks() {
        let named = |dir: &str, suffix: &str| name(Path::new(dir), suffix);
        assert_eq!(named("/w/my_app", "fix-1"), "sc-my_app-fix-1");
        assert_eq!(named("/w/a;b'$(x)", "#(y):.é"), "sc-a-b---x----y----");
        assert_eq!(named(&format!("/w/{}", "a".repeat(90)), "b").len(), 45);
    }

    #[test]
    fn pane_shell_is_the_persons_where_it_runs_the_script() {
        let of = |s: &str| shell(Some(OsStr::new(s)));
        assert_eq!(of("/bin/sh"), Path::new("/bin/sh"));
        for other in ["bash", "/nowhere/zsh", "/bin/cat", ""] {
            assert_eq!(of(other), Path::new("/bin/sh"), "{other}");
        }
        assert_eq!(shell(None), Path::new("/bin/sh"));
    }
}
