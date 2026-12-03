//! Spec 081 section 3.2: the rules are the `.gitignore` files of the base
//! export, at every depth, and nothing else is a rule.

use statecraft_run::trusted_git::BaseIgnore;
use std::path::Path;

struct Base {
    tree: tempfile::TempDir,
    git: tempfile::TempDir,
}

impl Base {
    fn new(files: &[(&str, &str)]) -> Self {
        let tree = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = tree.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self {
            tree,
            git: tempfile::tempdir().unwrap(),
        }
    }
    fn open(&self) -> BaseIgnore {
        BaseIgnore::open(self.tree.path(), self.git.path()).unwrap()
    }
}

fn file(rules: &mut BaseIgnore, path: &str) -> bool {
    rules.ignores(Path::new(path), false).unwrap()
}

fn directory(rules: &mut BaseIgnore, path: &str) -> bool {
    rules.ignores(Path::new(path), true).unwrap()
}

#[test]
fn nested_files_precedence_and_negation_are_gits() {
    let base = Base::new(&[
        (".gitignore", "target/\n*.log\nbuild/*\n!build/keep\n"),
        ("sub/.gitignore", "gen/\n!important.log\n"),
    ]);
    let mut rules = base.open();
    assert!(directory(&mut rules, "target"));
    assert!(file(&mut rules, "target/debug/deps/x.rlib"));
    assert!(file(&mut rules, "a.log"));
    assert!(file(&mut rules, "build/out"));
    assert!(!file(&mut rules, "build/keep"));
    // A nested file governs its own directory and below, and wins there.
    assert!(directory(&mut rules, "sub/gen"));
    assert!(!directory(&mut rules, "gen"));
    assert!(file(&mut rules, "sub/other.log"));
    assert!(!file(&mut rules, "sub/important.log"));
    assert!(!file(&mut rules, "src/main.rs"));
    assert!(!file(&mut rules, ".gitignore"));
}

#[test]
fn a_rule_that_names_directories_matches_only_a_directory() {
    let base = Base::new(&[(".gitignore", "target/\n"), ("held/file", "x")]);
    std::fs::write(base.tree.path().join("plain"), "x").unwrap();
    let mut rules = base.open();
    assert!(directory(&mut rules, "target"));
    // A link or a file named `target` is not a directory to the rule.
    assert!(!file(&mut rules, "target"));
    // The base holds each path as the other kind: the rules are not asked.
    assert!(!file(&mut rules, "held"));
    assert!(!directory(&mut rules, "plain"));
}

#[test]
fn the_git_directory_it_reads_carries_no_exclude_file_and_no_configuration() {
    let base = Base::new(&[(".gitignore", "base-ignored\n")]);
    let mut rules = base.open();
    assert!(file(&mut rules, "base-ignored"));
    let mut written: Vec<_> = std::fs::read_dir(base.git.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    written.sort();
    assert_eq!(written, ["HEAD", "objects", "refs"]);
    // With no configuration a rule is matched by exact case everywhere.
    assert!(!file(&mut rules, "Base-Ignored"));
}

#[test]
fn an_ignore_file_that_is_a_link_at_the_base_contributes_no_rules() {
    let base = Base::new(&[("rules", "secret\n")]);
    std::fs::create_dir(base.tree.path().join("linked")).unwrap();
    std::os::unix::fs::symlink("../rules", base.tree.path().join("linked/.gitignore")).unwrap();
    let mut rules = base.open();
    assert!(!file(&mut rules, "linked/secret"));
}

#[test]
fn a_name_that_reads_as_pathspec_magic_is_a_literal_path() {
    let base = Base::new(&[(".gitignore", "*.tmp\n")]);
    let mut rules = base.open();
    assert!(file(&mut rules, ":(top)x.tmp"));
    assert!(!file(&mut rules, ":!x"));
    assert!(file(&mut rules, "line\nbreak.tmp"));
}

#[test]
fn a_question_git_cannot_answer_is_an_error_and_not_an_answer() {
    let base = Base::new(&[(".gitignore", "*.tmp\n")]);
    let mut rules = base.open();
    assert!(rules.ignores(Path::new("../x.tmp"), false).is_err());
    assert!(rules.ignores(Path::new("/x.tmp"), false).is_err());
    assert!(rules.ignores(Path::new(""), false).is_err());
    // A path beyond a link of the base is one Git refuses to judge.
    std::os::unix::fs::symlink("/", base.tree.path().join("out")).unwrap();
    assert!(rules.ignores(Path::new("out/x.tmp"), false).is_err());
}
