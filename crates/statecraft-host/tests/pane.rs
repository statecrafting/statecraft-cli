//! Spec 194 section 3.9's desk rows against a `tmux` server of the test's own
//! and a stand-in tool. The server's socket, the home and the project are in a
//! temporary directory, so no test reaches a session of the person's.

#![cfg(unix)]

use statecraft_host::pane::{self, NotStarted, Pane, Start, Tmux};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const ONE: &str = "00000000-0000-4000-8000-000000000001";
const TWO: &str = "00000000-0000-4000-8000-000000000002";

struct Desk {
    home: tempfile::TempDir,
    tmux: Tmux,
}

impl Desk {
    fn new() -> Desk {
        let program = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join("tmux"))
            .find(|p| p.is_file())
            .expect("tmux is not on PATH");
        let home = tempfile::tempdir().unwrap();
        let tmux = Tmux::new(program)
            .env("HOME", home.path())
            .env("TMUX", "")
            .env("TMUX_TMPDIR", home.path());
        let desk = Desk { home, tmux };
        // Written by a child, so that no other test's child holds it open for
        // writing when it is run.
        let tool = "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > args\npwd -P > where\nexec sleep 600\n";
        let wrote = Command::new("/bin/sh")
            .args(["-c", r#"printf '%s' "$2" > "$1" && chmod 755 "$1""#, "sh"])
            .args([desk.tool().as_os_str(), tool.as_ref()])
            .status()
            .unwrap();
        assert!(wrote.success());
        desk
    }

    fn tool(&self) -> PathBuf {
        self.home.path().join("tool;")
    }

    fn project(&self, name: &str) -> PathBuf {
        let root = self.home.path().join(name);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn start(&self, id: &str, root: &Path, suffix: &str) -> Result<Pane, NotStarted> {
        self.tmux.start(&Start {
            id,
            name: &pane::name(root, suffix),
            root,
            shell: Path::new("/bin/sh"),
            tool: "stand-in",
            program: &self.tool(),
            args: &["--mode", "a b;", "$(touch ran)", "#{pane_id}"],
            bypass: false,
        })
    }

    fn tmux(&self, args: &[&str]) -> String {
        let out = self.tmux.command(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.tmux.command(["kill-server"]).output();
    }
}

/// A file the stand-in writes, once it holds something.
fn written(path: &Path) -> String {
    let began = Instant::now();
    loop {
        match std::fs::read_to_string(path) {
            Ok(text) if text.ends_with('\n') => return text,
            _ if began.elapsed() > Duration::from_secs(10) => {
                panic!("{} is not there", path.display())
            }
            _ => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[test]
fn pane_start_makes_one_session_and_nothing_given_is_read_as_shell_or_format() {
    let desk = Desk::new();
    assert_eq!(desk.tmux.list(), Ok(vec![]), "no server is no pane");
    let root = desk.project("a;b'$(touch ran)#(touch ran)#{pane_id} é;");
    let pane = desk
        .start(ONE, &root, "x;$(touch ran)#(touch ran)")
        .unwrap();
    assert_eq!(
        (pane.id.as_str(), pane.root.as_path(), pane.tool.as_str()),
        (ONE, root.as_path(), "stand-in")
    );
    assert!(pane.running && !pane.attached && !pane.bypass, "{pane:?}");
    assert_eq!(desk.tmux(&["list-sessions"]).lines().count(), 1);
    assert_eq!(desk.tmux.list(), Ok(vec![pane]));
    let here = written(&root.join("where"));
    assert_eq!(
        Path::new(here.trim_end_matches('\n')),
        root.canonicalize().unwrap()
    );
    assert_eq!(
        written(&root.join("args")),
        "--mode\na b;\n$(touch ran)\n#{pane_id}\n"
    );
    for dir in [root.as_path(), desk.home.path()] {
        assert!(!dir.join("ran").exists(), "a given value was run");
    }
}

#[test]
fn pane_list_find_and_stop_touch_no_other_session() {
    let desk = Desk::new();
    let root = desk.project("app");
    // The prototype's, by its name and options, and a person's own.
    desk.tmux(&["new-session", "-d", "-s", "sc-app-0", "sleep 600"]);
    desk.tmux(&["set-option", "-t", "=sc-app-0:", "@sc_tool", "claude"]);
    assert_eq!(desk.tmux.list(), Ok(vec![]));
    // Nor does this product's option with a value that is no id of its own.
    desk.tmux(&["set-option", "-t", "=sc-app-0:", "@statecraft_pane", "a b"]);
    assert_eq!(desk.tmux.list(), Ok(vec![]));
    let long = desk.start(ONE, &root, "10").unwrap();
    let other = desk.start(TWO, &root, "1").unwrap();
    assert_eq!(desk.tmux.list().unwrap().len(), 2);
    let find = |target: &str| desk.tmux.find(target).unwrap();
    assert_eq!(find("sc-app-1").as_ref(), Some(&other));
    assert_eq!(find(ONE).unwrap().id, long.id);
    for none in ["sc-app-0", "sc-app", "=sc-app-1", &ONE[..35], ""] {
        assert_eq!(find(none), None, "{none}");
    }
    // The shorter name is the start of the longer: only it ends.
    assert_eq!(desk.tmux.stop(&other), Ok(true));
    assert_eq!(find(TWO), None);
    assert_eq!(
        desk.tmux(&["list-sessions", "-F", "#{session_name}"]),
        "sc-app-0\nsc-app-10\n"
    );
    // Stopping one already gone finds it gone.
    assert_eq!(desk.tmux.stop(&other), Ok(true));
}

/// The verb gives none of these; a caller that does starts nothing.
#[test]
fn pane_start_refuses_what_a_list_could_not_give_back() {
    let desk = Desk::new();
    let root = desk.project("app");
    desk.tmux(&["new-session", "-d", "-s", "mine", "sleep 600"]);
    for (id, name, tool, wrong) in [
        ("", "sc-app-1", "stand-in", "id"),
        ("one;", "sc-app-1", "stand-in", "id"),
        (ONE, "", "stand-in", "name"),
        (ONE, "one;", "stand-in", "name"),
        (ONE, "one#(touch ran)", "stand-in", "name"),
        (ONE, "a:b", "stand-in", "name"),
        (ONE, "sc-app-1", "", "tool"),
        (ONE, "sc-app-1", "stand-in;", "tool"),
        (ONE, "sc-app-1", "stand in", "tool"),
    ] {
        let started = desk.tmux.start(&Start {
            id,
            name,
            root: &root,
            shell: Path::new("/bin/sh"),
            tool,
            program: &desk.tool(),
            args: &[],
            bypass: false,
        });
        assert_eq!(started, Err(NotStarted::Invalid(wrong)));
    }
    let sessions = desk.tmux(&["list-sessions", "-F", "#{session_name}"]);
    assert_eq!(sessions, "mine\n");
}

#[test]
fn pane_start_under_a_taken_name_starts_nothing() {
    let desk = Desk::new();
    let root = desk.project("app");
    let first = desk.start(ONE, &root, "1").unwrap();
    assert_eq!(desk.start(TWO, &root, "1"), Err(NotStarted::NameTaken));
    let left = desk.tmux.list().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, first.id);
}

#[test]
fn pane_start_of_a_tool_that_ends_at_once_is_not_answered_as_started() {
    let desk = Desk::new();
    let root = desk.project("app");
    std::fs::remove_file(desk.tool()).unwrap();
    match desk.start(ONE, &root, "1") {
        Err(NotStarted::Unknown(_)) => {}
        // Listed in the moment before its shell failed.
        Ok(_) => {
            let began = Instant::now();
            while !desk.tmux.list().unwrap().is_empty() {
                assert!(began.elapsed() < Duration::from_secs(5));
            }
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn pane_of_a_split_window_runs_while_its_own_tool_does() {
    let desk = Desk::new();
    let root = desk.project("app");
    let pane = desk.start(ONE, &root, "1").unwrap();
    desk.tmux(&["split-window", "-t", "=sc-app-1:", "sleep 600"]);
    let seen = desk.tmux.list().unwrap();
    assert_eq!((seen.len(), seen[0].running), (1, true));
    desk.tmux(&["kill-pane", "-t", "=sc-app-1:.0"]);
    let left = desk.tmux.find(ONE).unwrap().unwrap();
    assert!(!left.running, "only the person's own pane is left");
    assert_eq!(desk.tmux.stop(&pane), Ok(true));
}

/// A server the person keeps with no session in it has no pane either.
#[test]
fn pane_list_of_a_server_without_a_session_is_empty() {
    let desk = Desk::new();
    let pane = desk.start(ONE, &desk.project("app"), "1").unwrap();
    desk.tmux(&["set-option", "-s", "exit-empty", "off"]);
    assert_eq!(desk.tmux.stop(&pane), Ok(true));
    assert_eq!(desk.tmux.list(), Ok(vec![]));
    assert_ne!(desk.tmux(&["display-message", "-p", "#{pid}"]).trim(), "");
}

#[test]
fn pane_list_that_cannot_be_read_is_an_error_and_not_empty() {
    let desk = Desk::new();
    let root = desk.project("app");
    desk.start(ONE, &root, "1").unwrap();
    let sockets = std::fs::read_dir(desk.home.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("tmux-")
        })
        .unwrap();
    let socket = sockets.join("default");
    let set = |mode| std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(mode));
    set(0o000).unwrap();
    let read = desk.tmux.list();
    set(0o700).unwrap();
    assert!(read.is_err(), "{read:?}");
    let absent = Tmux::new("/nowhere/tmux");
    assert!(absent.list().is_err());
}
