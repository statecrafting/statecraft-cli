//! Spec 192 sections 3.1 and 3.2: the corpus at one checkout commit.

use crate::application::{Response, failed};
use crate::exit::Exit;
use crate::render::Answer;
use serde_json::json;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The most paths named in one `git ls-tree`, far below an argument list's
/// limit.
const PATHS: usize = 1000;

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, Response> {
    git_reading(root, args, &[])
}

/// Run git with `input` on its standard input.
fn git_reading(root: &Path, args: &[&str], input: &[u8]) -> Result<Vec<u8>, Response> {
    let program = statecraft_run::trusted_git::program().map_err(|e| failed(&e.to_string()))?;
    let mut child = Command::new(program)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| failed(&e.to_string()))?;
    let mut stdin = child.stdin.take().expect("piped");
    // Written beside the read: git answers before it has read everything. A
    // git that ends early says why by its status.
    let out = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(input));
        child.wait_with_output()
    })
    .map_err(|e| failed(&e.to_string()))?;
    if !out.status.success() {
        return Err(failed(&format!(
            "git {}: {}: {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(out.stdout)
}

fn text(bytes: Vec<u8>) -> Result<String, Response> {
    String::from_utf8(bytes)
        .map(|s| s.trim().to_string())
        .map_err(|e| failed(&e.to_string()))
}

fn state(root: &Path) -> Result<(String, Vec<u8>), Response> {
    let head = text(git(root, &["rev-parse", "--verify", "HEAD^{commit}"])?)?;
    let tree = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=no",
            "--ignore-submodules=untracked",
        ],
    )?;
    Ok((head, tree))
}

fn default_head(root: &Path, head: &str) -> Result<Option<String>, Response> {
    let refs = text(git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname) %(symref)",
            "refs/remotes/origin/",
        ],
    )?)?;
    if refs.is_empty() {
        return Ok(None);
    }
    let rows: Vec<Vec<&str>> = refs
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    let branch = match rows
        .iter()
        .find(|row| row.first() == Some(&"refs/remotes/origin/HEAD"))
    {
        Some(row) if row.len() == 3 => row[2].to_string(),
        _ => {
            let Some(bytes) = blob(root, head, ".statecraft/environment.json")? else {
                return Ok(None);
            };
            let manifest = statecraft_environment::manifest::Manifest::parse(&bytes)
                .map_err(|e| failed(&e.to_string()))?;
            let policy = statecraft_land::policy::Policy::from_project(&manifest.project)
                .map_err(|e| failed(&e))?;
            let Ok(mut supplied) = policy.require(&["default_branch"]) else {
                return Ok(None);
            };
            let branch = supplied.remove("default_branch").expect("required branch");
            format!(
                "refs/remotes/origin/{}",
                branch.value.as_str().expect("validated branch")
            )
        }
    };
    if !rows.iter().any(|row| row.first() == Some(&branch.as_str())) {
        return Ok(None);
    }
    text(git(
        root,
        &["rev-parse", "--verify", &format!("{branch}^{{commit}}")],
    )?)
    .map(Some)
}

fn blob(root: &Path, head: &str, path: &str) -> Result<Option<Vec<u8>>, Response> {
    let tree = git(
        root,
        &[
            "ls-tree",
            "-z",
            "--full-tree",
            head,
            "--",
            &format!(":(literal){path}"),
        ],
    )?;
    if tree.is_empty() {
        return Ok(None);
    }
    git(root, &["cat-file", "blob", &format!("{head}:{path}")]).map(Some)
}

/// The blobs at `head` of the `paths` it holds, read with one `git cat-file`
/// however many there are.
fn blobs(
    root: &Path,
    head: &str,
    paths: &[String],
) -> Result<BTreeMap<PathBuf, Vec<u8>>, Response> {
    let unread = |what: &str| failed(&format!("git answered {what} that cannot be read"));
    let mut names = Vec::new();
    let mut wanted = Vec::new();
    for some in paths.chunks(PATHS) {
        let specs: Vec<String> = some.iter().map(|p| format!(":(literal){p}")).collect();
        let mut args = vec!["ls-tree", "-z", "--full-tree", head, "--"];
        args.extend(specs.iter().map(String::as_str));
        let tree = git(root, &args)?;
        // `<mode> <type> <object>\t<path>`, each ended by a NUL.
        for row in tree.split(|b| *b == 0).filter(|row| !row.is_empty()) {
            let tab = row.iter().position(|b| *b == b'\t');
            let (about, path) = row.split_at(tab.ok_or_else(|| unread("a tree"))?);
            let object = about.rsplit(|b| *b == b' ').next().unwrap_or_default();
            names.push(PathBuf::from(OsStr::from_bytes(&path[1..])));
            wanted.extend_from_slice(object);
            wanted.push(b'\n');
        }
    }
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let answer = git_reading(root, &["cat-file", "--batch"], &wanted)?;
    let mut rest = &answer[..];
    let mut out = BTreeMap::new();
    for name in names {
        let blob = next_blob(&mut rest).ok_or_else(|| unread("an object"))?;
        out.insert(name, blob.to_vec());
    }
    Ok(out)
}

/// The next blob of a `cat-file --batch` answer: `<object> blob <size>`, a
/// newline, the bytes and a newline. `None` for any other object, and for one
/// git does not hold.
fn next_blob<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let line = rest.iter().position(|b| *b == b'\n')?;
    let header = std::str::from_utf8(&rest[..line]).ok()?;
    let mut words = header.split(' ').skip(1);
    let size: usize = match (words.next()?, words.next()?) {
        ("blob", size) => size.parse().ok()?,
        _ => return None,
    };
    let body = rest.get(line + 1..)?;
    let blob = body.get(..size)?;
    *rest = body.get(size..)?.strip_prefix(b"\n")?;
    Some(blob)
}

/// Spec 192 section 3.1: answer for a root resolved by the registry.
#[must_use]
pub fn answer(root: &Path) -> Response {
    match read(root) {
        Ok(answer) | Err(answer) => answer,
    }
}

fn read(root: &Path) -> Result<Response, Response> {
    let first = state(root)?;
    let default_head = default_head(root, &first.0)?;
    let report = if first.1.is_empty() {
        Some(crate::judge::report_source(root).and_then(|cli| cli.corpus_report_with_paths(root)))
    } else {
        None
    };
    let mut entries = Vec::new();
    let mut missing = false;
    if let Some(Ok((report, paths))) = &report {
        let at = |id: &str| {
            let listed = paths.get(id).cloned();
            listed.unwrap_or_else(|| statecraft_run::ratification::spec_path(id))
        };
        let files: Vec<String> = report.lifecycle.iter().map(|s| at(&s.id)).collect();
        for path in &files {
            if Path::new(path)
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
            {
                return Err(failed(
                    "spec-spine returned a spec path outside the repository",
                ));
            }
        }
        let held = blobs(root, &first.0, &files)?;
        for (spec, path) in report.lifecycle.iter().zip(&files) {
            let Some(bytes) = held.get(Path::new(path)) else {
                missing = true;
                continue;
            };
            entries.push(json!({
                "id": spec.id,
                "status": spec.status,
                "implementation": spec.implementation,
                "ready": report.ready.iter().any(|ready| ready.id == spec.id),
                "digest": format!("sha256:{}", statecraft_run::ratification::file_digest(bytes)),
            }));
        }
    }
    let last = state(root)?;
    let clean = first.1.is_empty() && last.1.is_empty();
    // Spec 192 section 3.2: the first row of its table that holds. A tree that
    // became dirty during the read is not clean, whether or not HEAD moved.
    let absent = if !clean {
        Some("tree-not-clean")
    } else if first.0 != last.0 {
        Some("head-moved")
    } else if missing {
        Some("spec-not-at-head")
    } else {
        None
    };
    match report {
        Some(Err(statecraft_run::report::ReportError::Moved { .. })) if first != last => {}
        Some(Err(error)) => return Err(crate::slice::report_error_answer(&error).erase()),
        _ => {}
    }
    entries.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let mut human = format!(
        "head: {}\ndefault head: {}\nclean: {clean}\n",
        first.0,
        default_head.as_deref().unwrap_or("null")
    );
    let specs = if let Some(reason) = absent {
        human.push_str(&format!("specs: absent ({reason})\n"));
        json!({ "absent": reason })
    } else {
        for entry in &entries {
            human.push_str(&format!(
                "{} {} {} ready={} {}\n",
                entry["id"].as_str().unwrap(),
                entry["status"].as_str().unwrap(),
                entry["implementation"].as_str().unwrap_or("null"),
                entry["ready"],
                entry["digest"].as_str().unwrap()
            ));
        }
        json!(entries)
    };
    Ok(Answer::new(
        json!({ "head": first.0, "defaultHead": default_head, "clean": clean, "specs": specs }),
        Exit::Ok,
        human,
    ))
}
