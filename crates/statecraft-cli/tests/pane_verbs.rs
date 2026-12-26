//! Spec 194 sections 3.2, 3.3 and 3.9 through the binary, against a stand-in
//! tool and a `tmux` server of the test's own. The home, the socket and every
//! program but `tmux` are the test's.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

use serde_json::{Value, json};
use statecraft_host::dir::HostDir;
use statecraft_host::questions::{self, Ask, LIMIT, Questions};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

struct Desk {
    home: tempfile::TempDir,
}

impl Desk {
    /// A home with an empty `bin`, which is first on every child's `PATH`.
    fn bare() -> Desk {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("bin")).unwrap();
        Desk { home }
    }

    /// The same with the machine's `tmux` and a stand-in for the tool, which
    /// writes its arguments beside itself, then a line, and waits.
    fn new() -> Desk {
        let desk = Desk::bare();
        let tmux = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join("tmux"))
            .find(|p| p.is_file())
            .expect("tmux is not on PATH");
        std::os::unix::fs::symlink(tmux, desk.at("bin/tmux")).unwrap();
        desk.version("2.1.357 (Claude Code)\n");
        desk.program(
            "claude",
            "#!/bin/sh\n[ \"$1\" = --version ] && { cat \"${0%/*}/../version\"; exit; }\necho \"$*\" > \"${0%/*}/../args\"\nseq 1 60\necho ready\nexec sleep 600\n",
        );
        desk
    }

    fn version(&self, text: &str) {
        std::fs::write(self.at("version"), text).unwrap();
    }

    fn at(&self, path: &str) -> PathBuf {
        self.home.path().join(path)
    }

    /// Written by a child, so that no other test's child holds it open for
    /// writing when it is run.
    fn program(&self, name: &str, text: &str) {
        let wrote = Command::new("/bin/sh")
            .args(["-c", r#"printf '%s' "$2" > "$1" && chmod 755 "$1""#, "sh"])
            .args([self.at("bin").join(name).as_os_str(), text.as_ref()])
            .status()
            .unwrap();
        assert!(wrote.success());
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("HOME", self.home.path())
            .env("STATECRAFT_HOME", self.at("product"))
            .env("SHELL", "/bin/sh")
            .env("TMUX_TMPDIR", self.home.path())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.at("bin").display()),
            );
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(Path::new(env!("CARGO_BIN_EXE_statecraft-cli")))
            .args(args)
            .output()
            .unwrap()
    }

    /// The exit code, and the report or the error's details.
    fn json(&self, args: &[&str]) -> (Option<i32>, Value) {
        let out = self.run(&[args, &["--json"]].concat());
        let v = json_naming::from_output(&out.stdout).unwrap_or_else(|e| panic!("{e}: {out:?}"));
        let part = if v["error"].is_null() {
            v["report"].clone()
        } else {
            v["error"]["details"].clone()
        };
        (out.status.code(), part)
    }

    fn reason(&self, args: &[&str]) -> Value {
        let (code, details) = self.json(args);
        assert_eq!(code, Some(2), "{args:?}: {details}");
        details["reason"].clone()
    }

    fn project(&self, name: &str) -> String {
        let root = self.at(name);
        std::fs::create_dir(&root).unwrap();
        let root = root.to_str().unwrap().to_string();
        let git = self
            .command(Path::new("git"))
            .args(["init", "-q", &root])
            .status();
        assert!(git.unwrap().success());
        // It is registered whatever else the project lacks for a run.
        self.run(&["project", "register", &root]);
        let listed = self.json(&["project", "list"]).1;
        assert_eq!(listed[0]["path"], json!(root), "{listed}");
        root
    }

    fn tmux(&self, args: &[&str]) -> String {
        let out = self
            .command(&self.at("bin/tmux"))
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    /// What `ask` gives once `done` holds of it.
    fn until<T: std::fmt::Debug>(ask: impl Fn() -> T, done: impl Fn(&T) -> bool) -> T {
        let began = Instant::now();
        loop {
            let got = ask();
            if done(&got) {
                return got;
            }
            assert!(began.elapsed() < Duration::from_secs(10), "{got:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn args(&self) -> String {
        let read = || std::fs::read_to_string(self.at("args")).unwrap_or_default();
        Desk::until(read, |text| text.ends_with('\n'))
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        if self.at("bin/tmux").exists() {
            self.tmux(&["kill-server"]);
        }
    }
}

#[test]
fn pane_operands_that_are_not_a_verbs_are_usage() {
    let desk = Desk::bare();
    for wrong in [
        &["pane", "start"][..],
        &["pane", "start", "/w"],
        &["pane", "start", "--tool", "claude"],
        &["pane", "start", "/w", "--tool", "vim"],
        &["pane", "start", "/w", "--tool", "claude", "--name"],
        &["pane", "start", "/w", "--tool", "claude", "--name", ""],
        &["pane", "start", "/w", "/x", "--tool", "claude"],
        &["pane", "start", "/w", "--tool", "claude", "--prompt"],
        &[
            "pane", "start", "/w", "--tool", "claude", "--bypass", "--bypass",
        ],
        &["pane", "list", "x"],
        &["pane", "attach"],
        &["pane", "attach", "x", "--json"],
        &["pane", "show"],
        &["pane", "show", "x", "--lines", "0"],
        &["pane", "show", "x", "--lines", "201"],
        &["pane", "show", "x", "--lines", "ten"],
        &["pane", "stop"],
        &["pane", "stop", "x", "y"],
    ] {
        assert_eq!(desk.run(wrong).status.code(), Some(3), "{wrong:?}");
    }
}

/// A run's agent starts, watches, reads and ends no pane, and the refusal
/// comes before anything is read, usage included.
#[test]
fn pane_verbs_but_list_are_refused_inside_a_run_attempt() {
    let desk = Desk::new();
    let root = desk.project("app");
    let start = ["pane", "start", &root, "--tool", "claude", "--name", "1"];
    assert_eq!(desk.json(&start).0, Some(0));
    for (key, value) in [("STATECRAFT_RUN_ID", "run-1"), ("STATECRAFT_ATTEMPT", "")] {
        let inside = |args: &[&str]| {
            let out = desk
                .command(Path::new(env!("CARGO_BIN_EXE_statecraft-cli")))
                .env(key, value)
                .args(args)
                .arg("--json")
                .output()
                .unwrap();
            let v = json_naming::from_output(&out.stdout).unwrap();
            (out.status.code(), v)
        };
        for args in [
            &["pane", "start", &root, "--tool", "claude", "--name", "2"][..],
            &["pane", "attach", "sc-app-1"],
            &["pane", "show", "sc-app-1"],
            &["pane", "stop", "sc-app-1"],
            &["pane", "stop"],
        ] {
            let (code, v) = inside(args);
            assert_eq!(code, Some(2), "{v}");
            assert_eq!(v["error"]["details"]["reason"], "inside-run-attempt");
        }
        let (code, v) = inside(&["pane", "list"]);
        assert_eq!(code, Some(0), "{v}");
        let panes = v["report"]["panes"].as_array().unwrap();
        assert_eq!(panes.len(), 1, "nothing was started or stopped");
    }
}

#[test]
fn pane_verbs_name_what_is_missing() {
    let desk = Desk::bare();
    let root = desk.project("app");
    let start = ["pane", "start", &root, "--tool", "claude"];
    let elsewhere = desk.at("other");
    std::fs::create_dir(&elsewhere).unwrap();
    let (code, _) = desk.json(&[
        "pane",
        "start",
        elsewhere.to_str().unwrap(),
        "--tool",
        "claude",
    ]);
    assert_eq!(code, Some(2), "a folder that is not registered");
    // The machine may have a tmux in /usr/bin, which this PATH leaves out.
    let bare = |args: &[&str]| {
        let out = desk
            .command(Path::new(env!("CARGO_BIN_EXE_statecraft-cli")))
            .env("PATH", desk.at("bin"))
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        let v = json_naming::from_output(&out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(2), "{v}");
        v["error"]["details"]["reason"].clone()
    };
    for args in [
        &start[..],
        &["pane", "list"],
        &["pane", "stop", "x"],
        &["pane", "show", "x"],
    ] {
        assert_eq!(bare(args), "tmux-missing", "{args:?}");
    }
    desk.program("tmux", "#!/bin/sh\necho 'lost server' >&2\nexit 1\n");
    assert_eq!(bare(&start), "tool-missing");
    // A tmux that fails is never an empty list, nor a pane that is not there.
    assert_eq!(bare(&["pane", "list"]), "panes-unreadable");
    assert_eq!(bare(&["pane", "stop", "x"]), "panes-unreadable");
}

#[test]
fn pane_start_asks_unless_bypass_is_given_and_the_list_shows_which() {
    let desk = Desk::new();
    let root = desk.project("app");
    let (code, one) = desk.json(&["pane", "start", &root, "--tool", "claude", "--name", "1"]);
    assert_eq!(code, Some(0), "{one}");
    assert_eq!(desk.args(), "--permission-mode manual\n");
    assert_eq!(
        (&one["name"], &one["mode"], &one["tool"], &one["project"]),
        (
            &json!("sc-app-1"),
            &json!("ask"),
            &json!("claude"),
            &json!(root)
        )
    );
    std::fs::remove_file(desk.at("args")).unwrap();
    let (code, two) = desk.json(&["pane", "start", &root, "--tool", "claude", "--bypass"]);
    assert_eq!(code, Some(0), "{two}");
    assert_eq!(desk.args(), "--permission-mode bypassPermissions\n");
    let time = two["name"]
        .as_str()
        .unwrap()
        .strip_prefix("sc-app-")
        .unwrap();
    assert!(time.len() == 6 && time.bytes().all(|b| b.is_ascii_digit()));

    let (_, listed) = desk.json(&["pane", "list"]);
    let mut modes: Vec<_> = listed["panes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["mode"].as_str().unwrap()))
        .collect();
    modes.sort_by_key(|(_, mode)| *mode);
    let id = |p: &Value| p["id"].as_str().unwrap().to_string();
    assert_eq!(modes, [(&*id(&one), "ask"), (&*id(&two), "bypass")]);
    assert_eq!(
        desk.reason(&["pane", "start", &root, "--tool", "claude", "--name", "1"]),
        "name-taken"
    );
}

#[test]
fn pane_show_and_stop_act_on_the_pane_named_exactly() {
    let desk = Desk::new();
    let root = desk.project("app");
    for suffix in ["1", "10"] {
        let start = ["pane", "start", &root, "--tool", "claude", "--name", suffix];
        assert_eq!(desk.json(&start).0, Some(0));
    }
    desk.tmux(&["new-session", "-d", "-s", "sc-app-0", "sleep 600"]);
    for other in ["sc-app-0", "sc-app", "=sc-app-1", "*"] {
        for verb in ["show", "stop", "attach"] {
            if verb == "attach" {
                let out = desk.run(&["pane", verb, other]);
                assert_eq!(out.status.code(), Some(2), "{out:?}");
            } else {
                assert_eq!(desk.reason(&["pane", verb, other]), "pane-unknown");
            }
        }
    }
    let lines = |n: &str| {
        let (code, v) = desk.json(&["pane", "show", "sc-app-1", "--lines", n]);
        assert_eq!(code, Some(0), "{v}");
        v["lines"].as_array().unwrap().clone()
    };
    Desk::until(|| lines("1"), |l| *l == [json!("ready")]);
    assert_eq!(lines("3"), ["59", "60", "ready"]);
    // What scrolled off the screen is there too.
    assert_eq!(lines("200").len(), 61);
    let (_, v) = desk.json(&["pane", "show", "sc-app-1"]);
    assert_eq!(v["lines"].as_array().unwrap().len(), 40);

    let (code, v) = desk.json(&["pane", "stop", "sc-app-1"]);
    assert_eq!((code, &v["result"]), (Some(0), &json!("stopped")));
    assert_eq!(desk.reason(&["pane", "stop", "sc-app-1"]), "pane-unknown");
    assert_eq!(
        desk.tmux(&["list-sessions", "-F", "#{session_name}"]),
        "sc-app-0\nsc-app-10\n"
    );
}

/// `pane attach` becomes `tmux`: under a terminal of its own, the person's
/// client is on that pane and no other.
#[test]
fn pane_attach_is_tmux_on_that_pane() {
    let desk = Desk::new();
    let root = desk.project("app");
    for suffix in ["1", "10"] {
        let start = ["pane", "start", &root, "--tool", "claude", "--name", suffix];
        assert_eq!(desk.json(&start).0, Some(0));
    }
    // A second tmux server gives the verb its terminal.
    let command = format!(
        "TMUX= TERM=screen '{}' pane attach sc-app-1",
        env!("CARGO_BIN_EXE_statecraft-cli")
    );
    desk.tmux(&["-L", "outer", "new-session", "-d", &command]);
    let clients = || desk.tmux(&["list-clients", "-F", "#{session_name}"]);
    Desk::until(clients, |c| c == "sc-app-1\n");
    let (_, v) = desk.json(&["pane", "list"]);
    for p in v["panes"].as_array().unwrap() {
        assert_eq!(p["attached"], p["name"] == "sc-app-1", "{p}");
    }
    desk.tmux(&["-L", "outer", "kill-server"]);
}

/// Spec 200 section 3.3: a measured version gets its hooks by a file of this
/// product's, and any other starts without and says so.
#[test]
fn pane_start_gives_hooks_to_a_measured_version_alone() {
    let desk = Desk::new();
    let root = desk.project("app");
    let start = |extra: &[&str]| {
        let (code, v) = desk.json(&[&["pane", "start", &root, "--tool", "claude"], extra].concat());
        assert_eq!(code, Some(0), "{v}");
        let args = desk.args();
        std::fs::remove_file(desk.at("args")).unwrap();
        (v, args)
    };
    for (version, reason) in [
        ("2.1.357 (Claude Code)\n", "version-not-measured"),
        ("", "version-unreadable"),
    ] {
        desk.version(version);
        let (v, args) = start(&["--name", reason]);
        assert_eq!(v["hooks"], json!({ "absent": reason }));
        assert_eq!(args, "--permission-mode manual\n");
    }
    desk.version("2.1.358 (Claude Code)\n");
    let (v, args) = start(&["--name", "bypass", "--bypass"]);
    assert_eq!(v["hooks"], json!({ "absent": "bypass" }));
    assert!(!args.contains("--settings"), "{args}");

    let (v, args) = start(&["--name", "1"]);
    assert_eq!(v["hooks"], "registered");
    let id = v["id"].as_str().unwrap();
    let file = desk.at(&format!(".statecraft-host/pane-{id}.json"));
    let expected = format!("--permission-mode manual --settings {}\n", file.display());
    assert_eq!(args, expected);
    let settings: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let hook = &settings["hooks"]["PermissionRequest"][0]["hooks"][0];
    let command = hook["command"].as_str().unwrap();
    assert!(
        command.ends_with(&format!(" __pane_hook claude {id}")),
        "{command}"
    );
    assert_eq!(hook["timeout"], 1860);

    // A name that is taken leaves no file, and an ended pane's goes.
    let files = || {
        let entries = std::fs::read_dir(desk.at(".statecraft-host")).unwrap();
        let paths = entries.map(|e| e.unwrap().path());
        paths.filter(|p| p.is_file()).collect::<Vec<_>>()
    };
    let taken = ["pane", "start", &root, "--tool", "claude", "--name", "1"];
    assert_eq!(desk.reason(&taken), "name-taken");
    assert_eq!(files(), std::slice::from_ref(&file));
    assert_eq!(desk.json(&["pane", "stop", id]).0, Some(0));
    let old = std::time::SystemTime::now() - Duration::from_secs(120);
    let stale = std::fs::File::options().write(true).open(&file).unwrap();
    stale.set_modified(old).unwrap();
    let (v, _) = start(&["--name", "2"]);
    let id = v["id"].as_str().unwrap();
    let kept = desk.at(&format!(".statecraft-host/pane-{id}.json"));
    assert_eq!(files(), [kept]);
}

#[test]
fn pane_list_shows_what_a_pane_asks_while_the_worker_runs() {
    let desk = Desk::new();
    let root = desk.project("app");
    let mut ids = Vec::new();
    for name in ["1", "2"] {
        let (_, v) = desk.json(&["pane", "start", &root, "--tool", "claude", "--name", name]);
        ids.push(v["id"].as_str().unwrap().to_string());
    }
    let open = |id: &str| {
        let (_, v) = desk.json(&["pane", "list"]);
        let panes = v["panes"].as_array().unwrap();
        let pane = panes.iter().find(|p| p["id"] == id).unwrap();
        pane["openQuestions"].clone()
    };
    assert_eq!(open(&ids[0]), json!({ "absent": "no-worker" }));

    let dir = HostDir::new(desk.at(".statecraft-host"));
    dir.ensure().unwrap();
    let worker = Questions::serve(&dir, LIMIT, Box::new(|| Some("q-1".into()))).unwrap();
    let ask = Ask {
        pane: ids[0].clone(),
        tool: "Bash".into(),
        input: "ab".repeat(32),
    };
    let asking = std::thread::spawn({
        let dir = dir.clone();
        move || questions::ask(&dir, ask, LIMIT)
    });
    let asked = Desk::until(|| open(&ids[0]), |q| q[0].is_object());
    assert_eq!(
        (&asked[0]["id"], &asked[0]["tool"]),
        (&json!("q-1"), &json!("Bash"))
    );
    assert_eq!(open(&ids[1]), json!([]));
    drop(worker);
    assert_eq!(asking.join().unwrap(), None);
}
