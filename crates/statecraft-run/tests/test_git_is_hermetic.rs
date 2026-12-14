//! Spec 157 section 3.2: test code obtains `git` only through its crate's
//! constructor, `tests/support/hermetic_git.rs`, which removes the six
//! variables that would point it at another repository (section 3.1).
//!
//! The check reads every `.rs` file under each crate's `tests/` directory and
//! every `#[cfg(test)]` item under its `src/`, and refuses any
//! `Command::new("git")` outside the constructor, naming the file and line.
//! It reads source text after removing comments and literals from view, so a
//! sentence or a sample that mentions the call is not one.

use std::path::{Path, PathBuf};

#[path = "support/hermetic_git.rs"]
mod run_git;

#[path = "../../statecraft-acceptance/tests/support/hermetic_git.rs"]
mod acceptance_git;

#[path = "../../statecraft-adapter/tests/support/hermetic_git.rs"]
mod adapter_git;

#[path = "../../statecraft-home/tests/support/hermetic_git.rs"]
mod home_git;

/// The variables the constructor removes, in section 3.1's order.
const REMOVED: [&str; 6] = [
    "GIT_DIR",
    "GIT_COMMON_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
];

/// Where each crate's constructor lives, relative to the crate.
const CONSTRUCTOR: &str = "tests/support/hermetic_git.rs";

/// Crates the check does not yet read. Spec 157 section 5 lands the work in
/// two pull requests: `statecraft-cli`'s sources are routed in the second,
/// which removes this entry.
const NOT_YET_ROUTED: &[&str] = &["statecraft-cli"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Code,
    Comment,
    Literal,
}

/// Classify every byte of `src` as code, comment or literal. A lexer, not a
/// parser: enough of Rust's lexical grammar to keep braces and the call
/// pattern inside comments, strings and character literals out of view.
fn classify(src: &str) -> Vec<Class> {
    let b = src.as_bytes();
    let mut class = vec![Class::Code; b.len()];
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut i = 0;
    while i < b.len() {
        let start = i;
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            class[start..i].fill(Class::Comment);
            continue;
        }
        if b[i..].starts_with(b"/*") {
            let mut depth = 0usize;
            while i < b.len() {
                if b[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if b[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            class[start..i].fill(Class::Comment);
            continue;
        }
        // A raw string: `r"..."`, `r#"..."#`, with an optional `b` or `c`.
        let prefix_ok = i == 0 || !ident(b[i - 1]);
        let raw_at = if prefix_ok && b[i] == b'r' {
            Some(i + 1)
        } else if prefix_ok && (b[i] == b'b' || b[i] == b'c') && b.get(i + 1) == Some(&b'r') {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = raw_at {
            let mut hashes = 0;
            while b.get(j) == Some(&b'#') {
                hashes += 1;
                j += 1;
            }
            if b.get(j) == Some(&b'"') {
                j += 1;
                let close: Vec<u8> = std::iter::once(b'"')
                    .chain(std::iter::repeat_n(b'#', hashes))
                    .collect();
                while j < b.len() && !b[j..].starts_with(&close) {
                    j += 1;
                }
                i = (j + close.len()).min(b.len());
                class[start..i].fill(Class::Literal);
                continue;
            }
        }
        if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(b.len());
            class[start..i].fill(Class::Literal);
            continue;
        }
        if b[i] == b'\'' {
            // A character literal, or a lifetime or label, which is code.
            if b.get(i + 1) == Some(&b'\\') {
                let mut j = i + 3;
                while j < b.len() && b[j] != b'\'' {
                    j += 1;
                }
                i = (j + 1).min(b.len());
                class[start..i].fill(Class::Literal);
                continue;
            }
            if let Some(c) = src[i + 1..].chars().next() {
                let end = i + 1 + c.len_utf8();
                if b.get(end) == Some(&b'\'') {
                    i = end + 1;
                    class[start..i].fill(Class::Literal);
                    continue;
                }
            }
        }
        i += 1;
    }
    class
}

/// Whether the code from `at` starts with `text`.
fn code_at(src: &str, class: &[Class], at: usize, text: &str) -> bool {
    src.as_bytes()[at..].starts_with(text.as_bytes())
        && class[at..at + text.len()].iter().all(|c| *c == Class::Code)
}

/// The next byte at or after `at` that is code and not whitespace.
fn next_code(src: &str, class: &[Class], mut at: usize) -> Option<usize> {
    let b = src.as_bytes();
    while at < b.len() && (class[at] == Class::Comment || b[at].is_ascii_whitespace()) {
        at += 1;
    }
    (at < b.len()).then_some(at)
}

/// Every `Command::new(..)` call in code: its byte offset, and its program
/// when that is a string literal.
fn commands(src: &str, class: &[Class]) -> Vec<(usize, Option<String>)> {
    let mut found = Vec::new();
    for (at, _) in src.match_indices("Command::new") {
        if !code_at(src, class, at, "Command::new") {
            continue;
        }
        let Some(open) = next_code(src, class, at + "Command::new".len()) else {
            continue;
        };
        if src.as_bytes()[open] != b'(' {
            continue;
        }
        let Some(arg) = next_code(src, class, open + 1) else {
            continue;
        };
        let mut end = arg;
        while end < class.len() && class[end] == Class::Literal {
            end += 1;
        }
        let literal = (end > arg).then(|| {
            src[arg..end]
                .trim_start_matches(['b', 'c', 'r'])
                .trim_matches('#')
                .trim_matches('"')
                .to_string()
        });
        found.push((at, literal));
    }
    found
}

/// Byte offsets of every call that builds Git by name or by a literal path:
/// `Command::new("git")`, or `Command::new("/usr/bin/git")`.
fn git_calls(src: &str, class: &[Class]) -> Vec<usize> {
    commands(src, class)
        .into_iter()
        .filter(|(_, program)| {
            program
                .as_deref()
                .is_some_and(|p| p == "git" || p.ends_with("/git"))
        })
        .map(|(at, _)| at)
        .collect()
}

/// Whether a `cfg` predicate holds only under test: `test` itself, or an
/// `all(..)` with `test` among its terms.
fn requires_test(predicate: &str) -> bool {
    let p: String = predicate.chars().filter(|c| !c.is_whitespace()).collect();
    p == "test"
        || p.strip_prefix("all(")
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|terms| terms.split(',').any(|t| t == "test"))
}

/// What a `src/` file holds under `#[cfg(test)]`: the byte ranges of the
/// items it gates, and the names of out-of-line modules it gates.
fn test_items(src: &str, class: &[Class]) -> (Vec<(usize, usize)>, Vec<String>) {
    let b = src.as_bytes();
    let mut ranges = Vec::new();
    let mut files = Vec::new();
    for (at, _) in src.match_indices("#[cfg(") {
        if !code_at(src, class, at, "#[cfg(") {
            continue;
        }
        // The predicate runs to the parenthesis that closes `cfg(`.
        let open = at + "#[cfg(".len();
        let mut depth = 1;
        let mut j = open;
        while j < b.len() && depth > 0 {
            if class[j] == Class::Code {
                match b[j] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
            }
            j += 1;
        }
        if !requires_test(&src[open..j - 1]) {
            continue;
        }
        // Past the `]` that closes the attribute.
        let j = if b.get(j) == Some(&b']') { j + 1 } else { j };
        // The gated item ends at its first `;` or at the brace closing its
        // first `{`, both outside parentheses and brackets.
        let mut nest = 0i32;
        let mut k = j;
        let mut end = None;
        while k < b.len() {
            if class[k] == Class::Code {
                match b[k] {
                    b'(' | b'[' => nest += 1,
                    b')' | b']' => nest -= 1,
                    b';' if nest == 0 => {
                        end = Some(k + 1);
                        break;
                    }
                    b'{' if nest == 0 => {
                        let mut braces = 0;
                        while k < b.len() {
                            if class[k] == Class::Code {
                                match b[k] {
                                    b'{' => braces += 1,
                                    b'}' => {
                                        braces -= 1;
                                        if braces == 0 {
                                            break;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            k += 1;
                        }
                        end = Some((k + 1).min(b.len()));
                        break;
                    }
                    _ => {}
                }
            }
            k += 1;
        }
        let end = end.unwrap_or(b.len());
        let item = &src[j..end];
        if item.trim_end().ends_with(';') {
            let words: Vec<&str> = item
                .trim_end_matches(';')
                .split(|c: char| c.is_whitespace() || c == ']')
                .filter(|w| !w.is_empty())
                .collect();
            if let Some(pos) = words.iter().position(|w| *w == "mod") {
                // A `#[path = "..."]` names the file; otherwise the module's
                // name does.
                let named = words
                    .windows(3)
                    .find(|w| w[0] == "#[path" && w[1] == "=")
                    .map(|w| format!("#path:{}", w[2].trim_matches('"')));
                if let Some(name) = named.or(words.get(pos + 1).map(|n| (*n).to_string())) {
                    files.push(name);
                }
            }
        }
        ranges.push((j, end));
    }
    (ranges, files)
}

/// The 1-based line of byte `at`.
fn line_of(src: &str, at: usize) -> usize {
    src[..at].bytes().filter(|c| *c == b'\n').count() + 1
}

/// Refusals for one test source read whole (a file under `tests/`, or an
/// out-of-line test module).
fn check_test_source(name: &str, src: &str, constructor: bool) -> Vec<String> {
    let class = classify(src);
    let mut refused = Vec::new();
    if constructor {
        let built = commands(src, &class).len();
        if built != 1 {
            refused.push(format!(
                "{name}: the constructor builds a command {built} times; it must build one"
            ));
        }
        for var in REMOVED {
            let quoted = format!("\"{var}\"");
            let named = src
                .match_indices(&quoted)
                .any(|(at, _)| class[at] == Class::Literal);
            if !named {
                refused.push(format!("{name}: the constructor does not remove {var}"));
            }
        }
        return refused;
    }
    for at in git_calls(src, &class) {
        refused.push(format!(
            "{name}:{}: Command::new(\"git\") outside the crate's constructor; use \
             hermetic_git::command() (spec 157 section 3.1)",
            line_of(src, at)
        ));
    }
    refused
}

/// Refusals for one `src/` file: only calls inside `#[cfg(test)]` items.
/// Returns the refusals and the out-of-line test modules it names.
fn check_src_file(name: &str, src: &str) -> (Vec<String>, Vec<String>) {
    let class = classify(src);
    let (ranges, files) = test_items(src, &class);
    let refused = git_calls(src, &class)
        .into_iter()
        .filter(|at| ranges.iter().any(|(s, e)| s <= at && at < e))
        .map(|at| {
            format!(
                "{name}:{}: Command::new(\"git\") in a #[cfg(test)] item; use \
                 crate::hermetic_git::command() (spec 157 section 3.1)",
                line_of(src, at)
            )
        })
        .collect();
    (refused, files)
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Where an out-of-line module `name` declared in `file` lives.
fn module_file(file: &Path, name: &str) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_str()?;
    let dir = file.parent()?;
    if let Some(path) = name.strip_prefix("#path:") {
        return Some(dir.join(path)).filter(|p| p.is_file());
    }
    let base = if matches!(stem, "lib" | "main" | "mod") {
        dir.to_path_buf()
    } else {
        dir.join(stem)
    };
    [
        base.join(format!("{name}.rs")),
        base.join(name).join("mod.rs"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

fn check_crate(krate: &Path, workspace: &Path) -> Vec<String> {
    let rel = |p: &Path| p.strip_prefix(workspace).unwrap().display().to_string();
    let mut refused = Vec::new();
    let mut tests = Vec::new();
    rust_files(&krate.join("tests"), &mut tests);
    for path in tests {
        let src = std::fs::read_to_string(&path).unwrap();
        let constructor = path == krate.join(CONSTRUCTOR);
        refused.extend(check_test_source(&rel(&path), &src, constructor));
    }
    let mut sources = Vec::new();
    rust_files(&krate.join("src"), &mut sources);
    for path in sources {
        let src = std::fs::read_to_string(&path).unwrap();
        let (found, modules) = check_src_file(&rel(&path), &src);
        refused.extend(found);
        for name in modules {
            let file = module_file(&path, &name)
                .unwrap_or_else(|| panic!("{}: no file for test module {name}", rel(&path)));
            let file = file.canonicalize().unwrap();
            if file.starts_with(krate.join("tests")) {
                // Read above, with the rest of `tests/`.
                continue;
            }
            let src = std::fs::read_to_string(&file).unwrap();
            refused.extend(check_test_source(&rel(&file), &src, false));
        }
    }
    refused
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn test_code_builds_git_only_through_its_crates_constructor() {
    let root = workspace();
    let mut crates: Vec<PathBuf> = std::fs::read_dir(root.join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("Cargo.toml").is_file())
        .collect();
    crates.sort();
    let mut read = 0;
    let mut refused = Vec::new();
    for krate in &crates {
        let name = krate.file_name().unwrap().to_str().unwrap();
        if NOT_YET_ROUTED.contains(&name) {
            continue;
        }
        read += 1;
        refused.extend(check_crate(krate, &root));
    }
    assert!(read >= 4, "the check read {read} crates");
    assert!(
        refused.is_empty(),
        "test code builds git outside its crate's constructor:\n{}",
        refused.join("\n")
    );
}

#[test]
fn each_constructor_removes_the_six_variables_before_the_caller_adds_one() {
    for (crate_name, program, mut git) in [
        ("statecraft-run", "git", run_git::command()),
        ("statecraft-acceptance", "git", acceptance_git::command()),
        ("statecraft-adapter", "git", adapter_git::command()),
        ("statecraft-home", "git", home_git::command()),
        (
            "statecraft-run",
            "/usr/bin/git",
            run_git::at("/usr/bin/git"),
        ),
        (
            "statecraft-acceptance",
            "/usr/bin/git",
            acceptance_git::at("/usr/bin/git"),
        ),
        (
            "statecraft-adapter",
            "/usr/bin/git",
            adapter_git::at("/usr/bin/git"),
        ),
        (
            "statecraft-home",
            "/usr/bin/git",
            home_git::at("/usr/bin/git"),
        ),
    ] {
        assert_eq!(git.get_program(), program, "{crate_name}");
        let removed: Vec<_> = git
            .get_envs()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.to_str().unwrap().to_string())
            .collect();
        for var in REMOVED {
            assert!(removed.iter().any(|k| k == var), "{crate_name}: {var}");
        }
        // A caller that names a repository on purpose does so after the
        // removal, and its setting is the one the command carries.
        git.env("GIT_DIR", "/named/on/purpose");
        let dir = git.get_envs().find(|(k, _)| *k == "GIT_DIR").unwrap().1;
        assert_eq!(
            dir,
            Some(std::ffi::OsStr::new("/named/on/purpose")),
            "{crate_name}"
        );
    }
}

#[test]
fn the_check_refuses_a_test_source_that_builds_git_itself() {
    let sample = r#"
use std::process::Command;

fn git(dir: &std::path::Path, args: &[&str]) {
    // Command::new("git") in a comment is not a call.
    let _ = "Command::new(\"git\") in a string is not one either";
    let out = Command::new("git").args(args).current_dir(dir).output();
    let _ = std::process::Command::new( "git" ).output();
    let _ = Command::new("/usr/bin/git").output();
    let _ = Command::new("gitk").output();
    let _ = out;
}
"#;
    let refused = check_test_source("crates/x/tests/sample.rs", sample, false);
    assert_eq!(refused.len(), 3, "{refused:#?}");
    for (refusal, line) in refused.iter().zip([7, 8, 9]) {
        let at = format!("crates/x/tests/sample.rs:{line}:");
        assert!(refusal.starts_with(&at), "{refused:#?}");
    }
    let routed = sample.replace("Command::new(\"git\")", "hermetic_git::command()");
    let routed = routed.replace("Command::new( \"git\" )", "hermetic_git::command()");
    let routed = routed.replace(
        "Command::new(\"/usr/bin/git\")",
        "hermetic_git::at(\"/usr/bin/git\")",
    );
    assert!(check_test_source("crates/x/tests/sample.rs", &routed, false).is_empty());
}

#[test]
fn the_check_refuses_a_test_module_but_not_the_product_code_beside_it() {
    let sample = r#"
pub fn trusted(root: &Path) -> bool {
    Command::new("git").arg("status").current_dir(root).status().is_ok()
}

#[cfg(any(target_os = "linux", test))]
fn either() { let _ = Command::new("git"); }

#[cfg(test)]
mod tests {
    fn brace_in_a_literal() -> char { '}' }
    fn git() { let _ = std::process::Command::new("git"); }
}

#[cfg(all(test, unix))]
fn unix_only() { let _ = Command::new("git"); }

#[cfg(test)]
mod elsewhere;

#[cfg(test)]
#[path = "../tests/support/hermetic_git.rs"]
mod hermetic_git;
"#;
    let (refused, modules) = check_src_file("crates/x/src/lib.rs", sample);
    assert_eq!(refused.len(), 2, "{refused:#?}");
    assert!(
        refused[0].starts_with("crates/x/src/lib.rs:12:"),
        "{refused:#?}"
    );
    assert!(
        refused[1].starts_with("crates/x/src/lib.rs:16:"),
        "{refused:#?}"
    );
    assert_eq!(
        modules,
        vec![
            "elsewhere".to_string(),
            "#path:../tests/support/hermetic_git.rs".to_string()
        ]
    );
}

#[test]
fn the_check_refuses_a_constructor_without_the_removal() {
    let real = std::fs::read_to_string(workspace().join("crates/statecraft-run").join(CONSTRUCTOR))
        .unwrap();
    assert!(check_test_source("run", &real, true).is_empty());
    let without = real.replace("\"GIT_INDEX_FILE\",", "");
    let refused = check_test_source("sample", &without, true);
    assert_eq!(
        refused,
        vec!["sample: the constructor does not remove GIT_INDEX_FILE".to_string()]
    );
    let twice = format!("{real}\nfn other() {{ let _ = Command::new(\"git\"); }}\n");
    assert_eq!(check_test_source("sample", &twice, true).len(), 1);
}
