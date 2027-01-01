//! The provider token's helper backend (spec 101).
//!
//! The operator names a program, once, with `provider token set --helper`,
//! and the supervisor runs it at launch instead of reading the token file.
//! The program is recorded as an argument vector in an owner-only document
//! beside the token file (section 3.1), the one place a helper is named
//! (section 3.4): no committed declaration, personal default, team policy or
//! run argument reaches this module.
//!
//! The helper is run with no shell, standard input empty, standard error
//! connected to the null device and never read, in its own process group,
//! and the group is killed at its timeout (section 3.2). Its standard output
//! is read into one fixed buffer of 16 KiB and one byte, which is zeroed when
//! dropped, and becomes the secret type (spec 046) as soon as it is
//! validated. No error here carries the output, the argument vector or the
//! program's path: a launch's refusal is recorded, and the record names the
//! backend class only (section 3.3).

use super::{TokenError, validate};
use crate::home::Layout;
use statecraft_secret::SecretString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The most standard output read; one byte more refuses (section 3.2 rule 5).
pub const OUTPUT_LIMIT: usize = 16 * 1024;

/// `timeoutSeconds` when the operator gives none, and its bounds.
pub const DEFAULT_TIMEOUT_SECONDS: u64 = 10;
const TIMEOUT_RANGE: std::ops::RangeInclusive<u64> = 1..=60;

/// `cacheSeconds`' bound; the default, 0, caches nothing.
const CACHE_MAX_SECONDS: u64 = 3600;

/// The largest helper document read.
const DOCUMENT_LIMIT: u64 = 64 * 1024;

/// Why a helper refused a launch or its configuration (section 3.2). Each
/// rendering starts with its code and carries no output, no argument and no
/// path the operator gave, except [`HelperError::Unsafe`] at `set`, which
/// names the work tree the operator's own program is in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HelperError {
    /// The document or the program it names is not acceptable.
    #[error("token-helper-unsafe: {0}")]
    Unsafe(String),
    /// The program could not be started.
    #[error("token-helper-spawn: the provider token helper could not be started ({0})")]
    Spawn(String),
    /// It did not finish within its timeout; its process group was killed.
    #[error(
        "token-helper-timeout: the provider token helper did not finish within {0} seconds; its process group was killed"
    )]
    Timeout(u64),
    /// It exited other than with status 0.
    #[error("token-helper-exit: the provider token helper exited with {0}")]
    Exit(String),
    /// It printed nothing but whitespace.
    #[error("token-helper-empty: the provider token helper printed no token")]
    Empty,
    /// It printed more than 16 KiB, or a token longer than 4096 bytes.
    #[error("token-helper-too-long: the provider token helper printed more than a token can be")]
    TooLong,
    /// What it printed is not one token.
    #[error("token-helper-malformed: the provider token helper's output is not one token: {0}")]
    Malformed(&'static str),
}

impl HelperError {
    /// The refusal code (section 3.2).
    pub fn code(&self) -> &'static str {
        match self {
            HelperError::Unsafe(_) => "token-helper-unsafe",
            HelperError::Spawn(_) => "token-helper-spawn",
            HelperError::Timeout(_) => "token-helper-timeout",
            HelperError::Exit(_) => "token-helper-exit",
            HelperError::Empty => "token-helper-empty",
            HelperError::TooLong => "token-helper-too-long",
            HelperError::Malformed(_) => "token-helper-malformed",
        }
    }
}

/// `credentials/claude-code-token-helper.json` (section 3.1).
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Document {
    /// The program, an absolute path, and its arguments, as given.
    pub argv: Vec<String>,
    /// 1 to 60.
    pub timeout_seconds: u64,
    /// 0 to 3600; 0 caches nothing.
    pub cache_seconds: u64,
}

/// Never the argument vector: an argument may name a vault item.
impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document")
            .field("argv", &format_args!("[{} redacted]", self.argv.len()))
            .field("timeout_seconds", &self.timeout_seconds)
            .field("cache_seconds", &self.cache_seconds)
            .finish()
    }
}

/// Why a document does not validate. The work tree is kept apart so that
/// only `set`'s answer names it.
struct Problem {
    reason: &'static str,
    work_tree: Option<PathBuf>,
}

impl Problem {
    fn plain(reason: &'static str) -> Self {
        Problem {
            reason,
            work_tree: None,
        }
    }
}

/// The nearest ancestor directory of `path` holding a `.git` entry.
fn work_tree_of(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .find(|dir| std::fs::symlink_metadata(dir.join(".git")).is_ok())
        .map(Path::to_path_buf)
}

impl Document {
    /// Section 3.1's rules, checked at `set` and again at every launch.
    fn check(&self) -> Result<(), Problem> {
        use std::os::unix::fs::PermissionsExt;
        if !TIMEOUT_RANGE.contains(&self.timeout_seconds) {
            return Err(Problem::plain("timeoutSeconds must be 1 to 60"));
        }
        if self.cache_seconds > CACHE_MAX_SECONDS {
            return Err(Problem::plain("cacheSeconds must be 0 to 3600"));
        }
        let Some(program) = self.argv.first() else {
            return Err(Problem::plain("the helper names no program"));
        };
        let program = Path::new(program);
        if !program.is_absolute() {
            return Err(Problem::plain(
                "the helper's program is not an absolute path; a bare name would be resolved through PATH",
            ));
        }
        match std::fs::metadata(program) {
            Ok(m) if m.is_file() && m.permissions().mode() & 0o111 != 0 => {}
            _ => {
                return Err(Problem::plain(
                    "the helper's program is not a regular, executable file",
                ));
            }
        }
        // The path as given and the file it resolves to: a link outside a
        // work tree to a program inside one is still the repository's.
        let resolved = std::fs::canonicalize(program).ok();
        let inside = work_tree_of(program).or_else(|| resolved.as_deref().and_then(work_tree_of));
        if let Some(tree) = inside {
            return Err(Problem {
                reason: "the helper's program is inside a Git work tree, which a repository could rewrite",
                work_tree: Some(tree),
            });
        }
        Ok(())
    }
}

/// Write the helper document (section 3.1): validated, owner-only, by a
/// no-replace rename, refused when the token file or a document exists. The
/// helper is not run.
pub fn set(
    home: &Path,
    argv: Vec<String>,
    timeout_seconds: Option<u64>,
    cache_seconds: Option<u64>,
) -> Result<(), TokenError> {
    let document = Document {
        argv,
        timeout_seconds: timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS),
        cache_seconds: cache_seconds.unwrap_or(0),
    };
    document.check().map_err(|p| {
        HelperError::Unsafe(match p.work_tree {
            Some(tree) => format!("{} ({})", p.reason, tree.display()),
            None => p.reason.to_string(),
        })
    })?;
    let mut bytes = serde_json::to_vec_pretty(&document)
        .map_err(|_| TokenError::Io("the helper document could not be encoded".into()))?;
    bytes.push(b'\n');
    super::write_new(
        home,
        &Layout::new(home).provider_token_helper_file(),
        ".claude-code-token-helper.",
        &bytes,
    )
}

/// Read and validate the helper document, as the token file is read: no
/// link followed, owner-only regular file, and section 3.1's rules. Never
/// runs the helper. No refusal names the program or the work tree, because
/// a launch's refusal is recorded.
pub fn read_document(home: &Path) -> Result<Document, HelperError> {
    read_document_at(&Layout::new(home).provider_token_helper_file())
}

pub(crate) fn read_document_at(path: &Path) -> Result<Document, HelperError> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let unsafe_document = || {
        HelperError::Unsafe(
            "the helper document is not an owner-only regular file; clear it and set it again"
                .into(),
        )
    };
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|_| unsafe_document())?;
    let meta = f.metadata().map_err(|_| unsafe_document())?;
    if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
        return Err(unsafe_document());
    }
    let mut bytes = Vec::new();
    f.by_ref()
        .take(DOCUMENT_LIMIT)
        .read_to_end(&mut bytes)
        .map_err(|_| unsafe_document())?;
    let document: Document = serde_json::from_slice(&bytes).map_err(|_| {
        HelperError::Unsafe(
            "the helper document does not validate; clear it and set it again".into(),
        )
    })?;
    document
        .check()
        .map_err(|p| HelperError::Unsafe(p.reason.to_string()))?;
    Ok(document)
}

/// The read buffer: one fixed allocation, never grown, so no copy of the
/// output is left in a released one, and zeroed when dropped, whether the
/// supervisor took it or not.
struct Output {
    bytes: Vec<u8>,
    len: usize,
}

impl Drop for Output {
    fn drop(&mut self) {
        self.bytes.fill(0);
        std::hint::black_box(&self.bytes);
    }
}

/// Kill the helper's process group: the program and every descendant that
/// stayed in it. Shelled out, as the adapter's supervisor does, because this
/// crate links no signal call; `--` keeps the negative pid an operand.
fn kill_group(child: &mut std::process::Child) {
    let _ = Command::new("/bin/kill")
        .args(["-s", "KILL", "--", &format!("-{}", child.id())])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// What one pass of [`run`]'s wait concludes.
#[derive(Debug, PartialEq, Eq)]
enum Pass {
    /// The helper exited and its output was read: use them.
    Done,
    /// The deadline had passed before this pass, and it did not finish.
    TimedOut,
    /// Look again.
    Wait,
}

/// A finished helper wins over the deadline: `expired` is whether the
/// deadline had passed when the pass began, and the pass then looked at the
/// child and the reader once more.
fn pass(expired: bool, exited: bool, read: bool) -> Pass {
    match (exited && read, expired) {
        (true, _) => Pass::Done,
        (false, true) => Pass::TimedOut,
        (false, false) => Pass::Wait,
    }
}

/// Run the helper once (section 3.2) and validate its output. The instant it
/// exited is returned with the token, for the cache.
fn run(
    document: &Document,
    home: &Path,
    validate: fn(&[u8]) -> Result<SecretString, TokenError>,
) -> Result<(SecretString, Instant), HelperError> {
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    let timeout = Duration::from_secs(document.timeout_seconds);
    let mut command = Command::new(&document.argv[0]);
    command
        .args(&document.argv[1..])
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command
        .spawn()
        .map_err(|e| HelperError::Spawn(e.kind().to_string()))?;
    let deadline = Instant::now() + timeout;
    let mut stdout = child.stdout.take().expect("stdout was piped");
    let (sender, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut output = Output {
            bytes: vec![0; OUTPUT_LIMIT + 1],
            len: 0,
        };
        while output.len < output.bytes.len() {
            match stdout.read(&mut output.bytes[output.len..]) {
                Ok(0) => break,
                Ok(n) => output.len += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        // A supervisor that stopped waiting drops the buffer, zeroing it.
        let _ = sender.send(output);
    });

    let mut status = None;
    let mut output: Option<Output> = None;
    let exited = loop {
        // Whether the deadline had passed is taken before this pass looks at
        // the child and the reader, so a helper that exited and was read in
        // time is never reported as timed out because the check ran first.
        let expired = Instant::now() >= deadline;
        if output.is_none() {
            output = received.try_recv().ok();
        }
        if output.as_ref().is_some_and(|o| o.len > OUTPUT_LIMIT) {
            kill_group(&mut child);
            return Err(HelperError::TooLong);
        }
        if status.is_none() {
            match child.try_wait() {
                Ok(Some(s)) => status = Some((s, Instant::now())),
                Ok(None) => {}
                Err(e) => {
                    kill_group(&mut child);
                    return Err(HelperError::Spawn(e.kind().to_string()));
                }
            }
        }
        match pass(expired, status.is_some(), output.is_some()) {
            Pass::Done => {
                let (s, at) = status.expect("a finished pass has the status");
                break (s, at);
            }
            Pass::TimedOut => {
                kill_group(&mut child);
                return Err(HelperError::Timeout(document.timeout_seconds));
            }
            Pass::Wait => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let (status, at) = exited;
    if !status.success() {
        return Err(HelperError::Exit(match (status.code(), status.signal()) {
            (Some(code), _) => format!("status {code}"),
            (None, Some(signal)) => format!("signal {signal}"),
            (None, None) => "an unknown status".to_string(),
        }));
    }
    let output = output.expect("the loop ends with the output");
    let token = validate(&output.bytes[..output.len]).map_err(|e| match e {
        TokenError::Malformed("empty") => HelperError::Empty,
        TokenError::Malformed("too long") => HelperError::TooLong,
        TokenError::Malformed(why) => HelperError::Malformed(why),
        _ => HelperError::Malformed("not a token"),
    })?;
    Ok((token, at))
}

/// One cached token (section 3.3): this process's memory only, for the
/// document it was produced under, until `until`.
struct Cached {
    home: PathBuf,
    document: Document,
    token: SecretString,
    until: Instant,
}

static CACHE: Mutex<Vec<Cached>> = Mutex::new(Vec::new());

fn cache() -> std::sync::MutexGuard<'static, Vec<Cached>> {
    CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Drop this home's cached token, if any (section 3.3: a refused launch
/// clears it).
pub fn forget_cached(home: &Path) {
    cache().retain(|c| c.home != home);
}

/// The token from the configured helper: the cached one while it lives,
/// otherwise the helper's output, cached when `cacheSeconds` is above zero.
pub fn obtain(home: &Path) -> Result<SecretString, HelperError> {
    obtain_at(home, Instant::now())
}

fn obtain_at(home: &Path, now: Instant) -> Result<SecretString, HelperError> {
    obtain_document(home, home, read_document(home)?, now, validate)
}

/// Resolve an account helper with an independent cache, in the product home.
pub(crate) fn obtain_account(
    home: &Path,
    path: &Path,
    validate: fn(&[u8]) -> Result<SecretString, TokenError>,
) -> Result<SecretString, HelperError> {
    let result = read_document_at(path)
        .and_then(|document| obtain_document(home, path, document, Instant::now(), validate));
    if result.is_err() {
        forget_cached(path);
    }
    result
}

pub(crate) fn encode(document: &Document) -> Result<Vec<u8>, TokenError> {
    document
        .check()
        .map_err(|p| HelperError::Unsafe(p.reason.to_string()))?;
    serde_json::to_vec(document).map_err(|_| TokenError::Io("helper encoding failed".into()))
}

fn obtain_document(
    home: &Path,
    key: &Path,
    document: Document,
    now: Instant,
    validate: fn(&[u8]) -> Result<SecretString, TokenError>,
) -> Result<SecretString, HelperError> {
    {
        let mut cached = cache();
        cached.retain(|c| c.until > now);
        if let Some(c) = cached
            .iter()
            .find(|c| c.home == key && c.document == document)
        {
            return Ok(c.token.clone());
        }
    }
    let (token, exited) = run(&document, home, validate)?;
    if document.cache_seconds > 0 {
        let mut cached = cache();
        cached.retain(|c| c.home != key);
        cached.push(Cached {
            home: key.to_path_buf(),
            token: token.clone(),
            until: exited + Duration::from_secs(document.cache_seconds),
            document,
        });
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A fake helper's token. Fixture bytes that authenticate nothing.
    const FAKE: &str = "fake-helper-token-0101";

    struct Fixture {
        _dir: tempfile::TempDir,
        home: PathBuf,
        bin: PathBuf,
    }

    /// A product home and a directory for fake helpers, outside any work
    /// tree (the temporary directory is not one).
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        assert_eq!(work_tree_of(&bin.join("x")), None);
        Fixture {
            _dir: dir,
            home,
            bin,
        }
    }

    impl Fixture {
        fn helper(&self, name: &str, body: &str) -> String {
            let path = self.bin.join(name);
            statecraft_adapter::fixture::install_script(
                &path,
                format!("#!/bin/sh\n{body}\n"),
                0o755,
            )
            .unwrap();
            path.display().to_string()
        }

        fn configure(&self, program: String, args: &[&str], cache: u64) {
            let mut argv = vec![program];
            argv.extend(args.iter().map(|a| (*a).to_string()));
            set(&self.home, argv, Some(2), Some(cache)).unwrap();
        }

        /// Every file under the fixture but nothing else carries `needle`.
        fn files_carrying(&self, needle: &str) -> Vec<PathBuf> {
            fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
                for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    let p = e.path();
                    match std::fs::symlink_metadata(&p) {
                        Ok(m) if m.is_dir() => walk(&p, out),
                        Ok(m) if m.is_file() => out.push(p),
                        _ => {}
                    }
                }
            }
            let mut files = Vec::new();
            walk(&self.home, &mut files);
            files
                .into_iter()
                .filter(|f| {
                    std::fs::read(f)
                        .unwrap_or_default()
                        .windows(needle.len())
                        .any(|w| w == needle.as_bytes())
                })
                .collect()
        }
    }

    #[test]
    fn v1_a_printed_token_is_resolved_and_reaches_the_gateway() {
        use super::super::gateway::{Gateway, Stream, Upstream};
        use std::io::Write;
        use std::net::{TcpListener, TcpStream};
        let f = fixture();
        let program = f.helper(
            "print",
            &format!("echo 'stderr-bytes-0101' >&2\nprintf '%s\\n' {FAKE}"),
        );
        f.configure(program, &[], 0);
        let document = Layout::new(&f.home).provider_token_helper_file();
        assert_eq!(
            std::fs::metadata(&document).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let (token, backend) = super::super::resolve(&f.home).unwrap();
        assert_eq!(backend, super::super::Backend::Helper);
        assert_eq!(token.expose(), FAKE);
        assert_eq!(format!("{token:?}"), "[redacted]");

        // The gateway holds it and sends it upstream; the child's request
        // carried only the attempt token.
        struct Plain(std::net::SocketAddr);
        impl Upstream for Plain {
            fn host(&self) -> &str {
                "provider.invalid"
            }
            fn connect(&self) -> std::io::Result<Box<dyn Stream>> {
                let s = TcpStream::connect(self.0)?;
                s.set_read_timeout(Some(Duration::from_secs(5)))?;
                Ok(Box::new(s))
            }
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let upstream = Plain(listener.local_addr().unwrap());
        let (sender, received) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            connection
                .set_read_timeout(Some(Duration::from_millis(500)))
                .unwrap();
            let mut bytes = Vec::new();
            let _ = connection.read_to_end(&mut bytes);
            let _ = connection.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            sender.send(bytes).unwrap();
        });
        let route = statecraft_adapter_claude_code::gateway::route().unwrap();
        let configuration = tempfile::tempdir().unwrap();
        let gateway = Gateway::open(
            &route,
            token,
            configuration.path(),
            std::sync::Arc::new(upstream),
        )
        .unwrap();
        let mut client = TcpStream::connect(gateway.address()).unwrap();
        write!(
            client,
            "POST /v1/messages HTTP/1.1\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            gateway.attempt_token()
        )
        .unwrap();
        let mut answer = Vec::new();
        let _ = client.read_to_end(&mut answer);
        let forwarded = received.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(
            forwarded.windows(FAKE.len()).any(|w| w == FAKE.as_bytes()),
            "the helper's token was not forwarded"
        );
        drop(gateway);

        // I-1: neither the token nor the helper's stderr is in any file.
        assert!(f.files_carrying(FAKE).is_empty());
        assert!(f.files_carrying("stderr-bytes-0101").is_empty());
    }

    #[test]
    fn v1_every_failing_helper_refuses_with_its_code_and_quotes_nothing() {
        let f = fixture();
        let cases: [(&str, String, &str); 6] = [
            (
                "exit",
                format!("printf '%s' {FAKE}\necho secret-stderr >&2\nexit 3"),
                "token-helper-exit",
            ),
            ("sleep", "exec /bin/sleep 30".into(), "token-helper-timeout"),
            ("nothing", "exit 0".into(), "token-helper-empty"),
            (
                "flood",
                "/usr/bin/head -c 20000 /dev/zero | /usr/bin/tr '\\0' 'a'".into(),
                "token-helper-too-long",
            ),
            (
                "two",
                format!("printf '%s\\n%s\\n' {FAKE} second-token"),
                "token-helper-malformed",
            ),
            (
                "spaced",
                format!("printf '%s %s' {FAKE} more"),
                "token-helper-malformed",
            ),
        ];
        for (name, body, code) in cases {
            let program = f.helper(name, &body);
            f.configure(program.clone(), &["--item", "vault-item-0101"], 0);
            let started = Instant::now();
            let refused = super::super::resolve(&f.home).unwrap_err();
            let TokenError::Helper(e) = &refused else {
                panic!("{name}: {refused:?}");
            };
            assert_eq!(e.code(), code, "{name}: {refused}");
            let text = refused.to_string();
            assert!(text.starts_with(code), "{text}");
            for quoted in [
                FAKE,
                "second-token",
                "secret-stderr",
                "vault-item-0101",
                &program,
            ] {
                assert!(!text.contains(quoted), "{name}: {text}");
                assert!(!format!("{refused:?}").contains(quoted), "{name}");
            }
            if name == "sleep" {
                assert!(started.elapsed() < Duration::from_secs(10));
            }
            if name == "exit" {
                assert_eq!(
                    text,
                    "token-helper-exit: the provider token helper exited with status 3"
                );
            }
            assert!(super::super::clear(&f.home).unwrap());
        }
    }

    #[test]
    fn r1_a_helper_finished_when_the_deadline_is_seen_is_not_a_timeout() {
        // The pass that first sees the deadline still looks at the child and
        // the reader, and a helper that exited and was read is used.
        assert_eq!(pass(true, true, true), Pass::Done);
        assert_eq!(pass(false, true, true), Pass::Done);
        assert_eq!(pass(true, true, false), Pass::TimedOut);
        assert_eq!(pass(true, false, true), Pass::TimedOut);
        assert_eq!(pass(true, false, false), Pass::TimedOut);
        assert_eq!(pass(false, true, false), Pass::Wait);
        assert_eq!(pass(false, false, false), Pass::Wait);
    }

    #[test]
    fn r1_the_timeout_kills_the_helpers_descendants() {
        let f = fixture();
        let marker = f.bin.join("descendant-survived");
        let program = f.helper(
            "spawner",
            &format!(
                "( /bin/sleep 3; /usr/bin/touch {} ) &\nexec /bin/sleep 30",
                marker.display()
            ),
        );
        let mut argv = vec![program];
        argv.push("x".into());
        set(&f.home, argv, Some(1), None).unwrap();
        let refused = obtain(&f.home).unwrap_err();
        assert_eq!(refused.code(), "token-helper-timeout");
        std::thread::sleep(Duration::from_secs(4));
        assert!(!marker.exists(), "a descendant outlived the timeout");
    }

    #[test]
    fn r1_no_shell_empty_stdin_and_the_home_as_working_directory() {
        let f = fixture();
        let seen = f.bin.join("seen");
        let program = f.helper(
            "witness",
            &format!(
                "printf '%s|%s|' \"$1\" \"$#\" > {seen}\n/bin/pwd >> {seen}\n/bin/cat >> {seen}\nprintf '%s' {FAKE}",
                seen = seen.display()
            ),
        );
        f.configure(program, &["$HOME;echo x"], 0);
        assert_eq!(obtain(&f.home).unwrap().expose(), FAKE);
        let recorded = std::fs::read_to_string(&seen).unwrap();
        assert_eq!(recorded, format!("$HOME;echo x|1|{}\n", f.home.display()));
    }

    #[test]
    fn r3_set_refuses_a_second_backend_and_a_launch_finding_both_refuses() {
        let f = fixture();
        let program = f.helper("print", &format!("printf '%s' {FAKE}"));
        super::super::set(&f.home, b"file-token-0101").unwrap();
        assert_eq!(
            set(&f.home, vec![program.clone()], None, None),
            Err(TokenError::Exists)
        );
        assert!(super::super::clear(&f.home).unwrap());
        f.configure(program, &[], 0);
        assert_eq!(
            super::super::set(&f.home, b"file-token-0101"),
            Err(TokenError::Exists)
        );
        assert_eq!(
            super::super::configured(&f.home),
            Ok(Some(super::super::Backend::Helper))
        );
        // Both present, by a hand outside the verbs.
        let file = Layout::new(&f.home).provider_token_file();
        std::fs::write(&file, "file-token-0101").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let refused = super::super::resolve(&f.home).unwrap_err();
        assert_eq!(refused, TokenError::Both);
        let text = refused.to_string();
        assert!(
            text.contains("claude-code-token-helper.json")
                && text.contains("credentials/claude-code-token ")
        );
        assert!(super::super::clear(&f.home).unwrap());
        assert_eq!(super::super::configured(&f.home), Ok(None));
    }

    #[test]
    fn section_3_1_the_document_and_program_rules() {
        let f = fixture();
        let program = f.helper("print", &format!("printf '%s' {FAKE}"));
        let unsafe_code = |r: Result<(), TokenError>| match r {
            Err(TokenError::Helper(e)) => e.code(),
            other => panic!("{other:?}"),
        };
        for (argv, timeout, cache) in [
            (vec!["print".to_string()], None, None),
            (vec![], None, None),
            (vec![f.bin.display().to_string()], None, None),
            (vec![program.clone()], Some(0), None),
            (vec![program.clone()], Some(61), None),
            (vec![program.clone()], None, Some(3601)),
        ] {
            assert_eq!(
                unsafe_code(set(&f.home, argv, timeout, cache)),
                "token-helper-unsafe"
            );
        }
        // A program inside a work tree is refused at set, naming the tree.
        let tree = f.bin.join("repository");
        std::fs::create_dir_all(tree.join(".git")).unwrap();
        std::fs::create_dir_all(tree.join("tools")).unwrap();
        let inside = tree.join("tools/print");
        std::fs::copy(&program, &inside).unwrap();
        let refused = set(&f.home, vec![inside.display().to_string()], None, None).unwrap_err();
        assert!(
            refused.to_string().contains(&tree.display().to_string()),
            "{refused}"
        );
        // And through a link from outside.
        let link = f.bin.join("linked");
        std::os::unix::fs::symlink(&inside, &link).unwrap();
        assert_eq!(
            unsafe_code(set(&f.home, vec![link.display().to_string()], None, None)),
            "token-helper-unsafe"
        );
        // A work tree that appears after set is caught at launch, unnamed.
        let later = f.bin.join("later");
        std::fs::create_dir_all(&later).unwrap();
        let moved = later.join("print");
        statecraft_adapter::fixture::install_copy(program.as_ref(), &moved).unwrap();
        f.configure(moved.display().to_string(), &[], 0);
        let document = Layout::new(&f.home).provider_token_helper_file();
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&document).unwrap()).unwrap();
        assert_eq!(written["timeoutSeconds"], 2);
        assert_eq!(written["cacheSeconds"], 0);
        assert!(!format!("{:?}", read_document(&f.home).unwrap()).contains("print"));
        std::fs::create_dir_all(later.join(".git")).unwrap();
        let refused = obtain(&f.home).unwrap_err();
        assert_eq!(refused.code(), "token-helper-unsafe");
        assert!(!refused.to_string().contains(&later.display().to_string()));
        std::fs::remove_dir_all(later.join(".git")).unwrap();
        // The document is read like the token file.
        std::fs::set_permissions(&document, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(obtain(&f.home).unwrap_err().code(), "token-helper-unsafe");
        std::fs::set_permissions(&document, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::write(&document, b"{\"argv\": [], \"shell\": true}").unwrap();
        assert_eq!(obtain(&f.home).unwrap_err().code(), "token-helper-unsafe");
        std::fs::remove_file(&document).unwrap();
        let elsewhere = f.bin.join("elsewhere.json");
        std::fs::write(
            &elsewhere,
            serde_json::to_vec(&Document {
                argv: vec![program],
                timeout_seconds: 2,
                cache_seconds: 0,
            })
            .unwrap(),
        )
        .unwrap();
        std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &document).unwrap();
        assert_eq!(obtain(&f.home).unwrap_err().code(), "token-helper-unsafe");
    }

    #[test]
    fn v1_a_cached_token_is_reused_within_its_lifetime_and_refetched_after() {
        let f = fixture();
        let count = f.bin.join("runs");
        let program = f.helper(
            "counting",
            &format!("echo run >> {}\nprintf '%s' {FAKE}", count.display()),
        );
        let runs = || {
            std::fs::read_to_string(&count)
                .map(|s| s.lines().count())
                .unwrap_or(0)
        };
        f.configure(program, &[], 60);
        let now = Instant::now();
        assert_eq!(obtain_at(&f.home, now).unwrap().expose(), FAKE);
        assert_eq!(obtain_at(&f.home, now).unwrap().expose(), FAKE);
        assert_eq!(super::super::resolve(&f.home).unwrap().0.expose(), FAKE);
        assert_eq!(runs(), 1, "the cached token was not reused");
        // After its lifetime the helper is run again.
        let later = Instant::now() + Duration::from_secs(61);
        assert_eq!(obtain_at(&f.home, later).unwrap().expose(), FAKE);
        assert_eq!(runs(), 2);
        // A refused launch clears it.
        assert_eq!(obtain(&f.home).unwrap().expose(), FAKE);
        assert_eq!(runs(), 2);
        let file = Layout::new(&f.home).provider_token_file();
        std::fs::write(&file, "file-token-0101").unwrap();
        assert_eq!(
            super::super::resolve(&f.home).unwrap_err(),
            TokenError::Both
        );
        std::fs::remove_file(&file).unwrap();
        assert_eq!(obtain(&f.home).unwrap().expose(), FAKE);
        assert_eq!(runs(), 3);
        // Without a cache, every launch runs the helper; nothing is written.
        super::super::clear(&f.home).unwrap();
        let program = f.helper(
            "uncached",
            &format!("echo run >> {}\nprintf '%s' {FAKE}", count.display()),
        );
        f.configure(program, &[], 0);
        obtain(&f.home).unwrap();
        obtain(&f.home).unwrap();
        assert_eq!(runs(), 5);
        assert!(f.files_carrying(FAKE).is_empty());
    }
}
