//! Isolated launch fixture for spec 168, using the existing fake provider.

#[path = "fake_provider.rs"]
mod fake_provider;
#[path = "hermetic_git.rs"]
mod hermetic_git;
#[path = "provider_token.rs"]
mod provider_token;
use fake_provider::{FAKE_PROVIDER, as_linked};

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn executable(path: &Path, script: &str) {
    // Staged and copied, never written in place: a script this process wrote
    // and then exec'd is the `ETXTBSY` race spec 004 records.
    statecraft_adapter::fixture::install_script(path, script, 0o755).unwrap();
}

fn code(out: &Output) -> i32 {
    out.status.code().expect("exited by itself")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

pub struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    pub fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }
    pub fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }
    pub fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }
    pub fn root(&self) -> String {
        self.project().display().to_string()
    }

    pub fn git(&self, args: &[&str]) {
        let out = hermetic_git::command()
            .args(args)
            .current_dir(self.project())
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text(&out));
    }

    pub fn cli(&self, args: &[&str]) -> Output {
        self.cli_with(args, &[])
    }

    /// [`Fixture::cli`] with more names in the operator's environment.
    pub fn cli_with(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
            .args(args)
            .env_clear()
            .env("STATECRAFT_HOME", self.home())
            .env("STATECRAFT_NATIVE_ROOT", self.dir.path().join("native"))
            .env("HOME", self.dir.path())
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin().display()))
            .env("USER", "fixture-operator")
            .envs(extra.iter().copied())
            .output()
            .unwrap()
    }

    /// Initialization, the explicit harness requirement, the instruction
    /// bridge, a commit so the workspace holds all of it, and the consent to
    /// be driven: the operator's route, in order.
    pub fn new() -> Self {
        Self::with(true)
    }

    /// The same route, with or without the explicit requirement.
    pub fn with(require: bool) -> Self {
        let f = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        provider_token::with_token(f.home());
        std::fs::create_dir_all(f.project()).unwrap();
        std::fs::create_dir_all(f.bin()).unwrap();
        std::fs::write(f.dir.path().join(".claude.json"), b"{}").unwrap();
        f.git(&["init", "--quiet", "--initial-branch=main"]);
        f.git(&["config", "user.email", "fixture@example.invalid"]);
        f.git(&["config", "user.name", "fixture"]);
        f.git(&["config", "commit.gpgsign", "false"]);
        std::fs::write(f.project().join("README.md"), "x\n").unwrap();
        f.git(&["add", "."]);
        f.git(&["commit", "--quiet", "-m", "base"]);

        // A synthetic scheduler input, so `run` has a unit of work. It creates
        // and ratifies no spec anywhere.
        executable(
            &f.bin().join("spec-spine"),
            &as_linked(
                r#"#!/bin/sh
case "$*" in
  --version) echo 'spec-spine 0.20.0' ;;
  check|'check --help') exit 0 ;;
  compile|index) exit 0 ;;
  'registry plan --json') echo '{"ready":[{"id":"replay","title":"recorded stream"},{"id":"next","title":"next stream"}]}' ;;
  'registry list --json') echo '{"items":[{"id":"replay","status":"approved","implementation":"pending"},{"id":"next","status":"approved","implementation":"pending"}]}' ;;
  'verify '*' --plan --json') printf '{"exitCode":0,"ok":true,"report":{"commands":[],"skipped":[],"specId":"%s"},"schemaVersion":"0.6.0","verb":"verify"}' $2 ;;
  *) exit 3 ;;
esac
"#,
            ),
        );
        let recorded = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../statecraft-adapter-claude-code/testdata/stream/success.jsonl");
        std::fs::copy(recorded, f.bin().join("native.jsonl")).unwrap();
        executable(&f.bin().join("claude"), FAKE_PROVIDER);

        let root = f.root();
        let mut steps = vec![
            (vec!["home", "apply"], &[0, 1][..]),
            (vec!["init", "apply", &root], &[0, 1]),
        ];
        if require {
            steps.push((vec!["harness", "upgrade", &root], &[0]));
        }
        for (args, ok) in steps {
            let out = f.cli(&args);
            assert!(ok.contains(&code(&out)), "{args:?}: {}", text(&out));
        }
        std::fs::write(
            f.project().join("AGENTS.md"),
            "@.statecraft/AGENTS.md\n\n# the fixture project\n",
        )
        .unwrap();
        f.git(&["add", "-A"]);
        f.git(&["commit", "--quiet", "-m", "managed"]);
        for args in [["project", "register"], ["project", "arm"]] {
            let out = f.cli(&[args[0], args[1], &f.root()]);
            assert!(code(&out) <= 1, "{args:?}: {}", text(&out));
        }
        f
    }
}

impl Fixture {
    pub fn pool(&self) {
        std::fs::remove_file(self.home().join("credentials/claude-code-token")).unwrap();
    }

    pub fn requests(&self, count: usize) {
        let requests = format!(
            r#"
for n in $(/usr/bin/seq 1 {count}); do
  /usr/bin/curl --max-time 10 -s -o /dev/null -X POST \
    -H "Authorization: Bearer $CLAUDE_CODE_OAUTH_TOKEN" \
    -H 'Content-Type: application/json' --data '{{}}' \
    "$ANTHROPIC_BASE_URL/v1/messages?beta=true"
done
"#
        );
        let marker = "/usr/bin/sed -n '4,$p' \"$here/native.jsonl\"";
        executable(
            &self.bin().join("claude"),
            &FAKE_PROVIDER.replace(marker, &(requests + marker)),
        );
    }

    pub fn entries(&self) -> Vec<statecraft_run::record::Entry> {
        statecraft_run::record::Chain::open(&self.home(), &self.project())
            .unwrap()
            .0
            .entries()
            .to_vec()
    }

    pub fn launch(&self, id: &str, extra: &[&str], upstream: std::net::SocketAddr) -> Output {
        let root = self.root();
        let mut args = vec!["run", &root, id, "--json"];
        args.extend_from_slice(extra);
        self.cli_with(
            &args,
            &[("STATECRAFT_TEST_GATEWAY_UPSTREAM", &upstream.to_string())],
        )
    }
}

/// A recording stand-in with usage-bearing responses, including provider 429s.
pub fn provider(statuses: Vec<u16>) -> (std::net::SocketAddr, std::sync::mpsc::Receiver<String>) {
    provider_with(statuses, || {})
}

pub fn provider_with(
    statuses: Vec<u16>,
    before_response: impl Fn() + Send + 'static,
) -> (std::net::SocketAddr, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for status in statuses {
            let (mut connection, _) = listener.accept().unwrap();
            connection
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut head = Vec::new();
            let mut one = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                connection.read_exact(&mut one).unwrap();
                head.push(one[0]);
            }
            let mut request = String::from_utf8(head).unwrap();
            let length = request
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|n| n.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            let mut body = vec![0; length];
            connection.read_exact(&mut body).unwrap();
            request.push_str(std::str::from_utf8(&body).unwrap());
            before_response();
            let body = r#"{"type":"message","model":"claude-opus-5-5","usage":{"input_tokens":60,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":50}}"#;
            write!(connection, "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            if sender.send(request).is_err() {
                return;
            }
        }
    });
    (address, received)
}
