//! Spec 004 section 3.18: real OS policy, fixed probe and inert reads.

use statecraft_adapter::boundary::{DataRoot, Grant, Policy, Prepared, Probe};
use std::fs;
use std::os::fd::AsRawFd;
use std::path::Path;

#[test]
fn exact_policy_preserves_readonly_access_and_denies_evidence_access() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    for directory in [
        "home",
        "home/records",
        "home/exchange",
        "workspace",
        "target",
        "other-workspace",
    ] {
        fs::create_dir_all(root.join(directory)).unwrap();
    }
    for file in [
        "home/sentinel",
        "home/records/sentinel",
        "target/sentinel",
        "home/exchange/gate.log",
    ] {
        fs::write(root.join(file), b"unchanged").unwrap();
    }
    let policy = Policy {
        inaccessible: vec![root.join("home")],
        readonly: vec![root.join("target")],
        readable: vec![root.join("home/exchange")],
        writable: vec![
            Grant {
                path: root.join("workspace"),
                directory: true,
            },
            Grant {
                path: root.join("home/exchange/gate.log"),
                directory: false,
            },
        ],
        adjacent_prefixes: vec![],
    };
    let mut prepared = Prepared::prepare(policy).unwrap();
    let protected = fs::File::open(root.join("home/sentinel")).unwrap();
    let socket_path = root.join("service.sock");
    let _unix = std::os::unix::net::UnixListener::bind(&socket_path).unwrap();
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let probe = Probe {
        home: root.join("home/sentinel"),
        records: root.join("home/records/sentinel"),
        target: root.join("target/sentinel"),
        workspace: root.join("workspace/probe"),
        gate: root.join("home/exchange/gate.log"),
        unix_socket: socket_path,
        loopback_port: tcp.local_addr().unwrap().port(),
        supervisor: std::process::id(),
        protected_fd: protected.as_raw_fd(),
    };
    if let Err(refusal) =
        prepared.self_test(Path::new(env!("CARGO_BIN_EXE_statecraft-cli")), &probe)
    {
        panic!("{refusal}");
    }
    assert!(prepared.record().self_test.values().all(|v| *v));
    assert!(!prepared.record().open_items.is_empty());
    // A failed probe cannot replace the durable evidence of an admitted test.
    // Naming inaccessible data as the positive read must refuse, not weaken
    // the policy until the probe passes.
    let admitted = prepared.record().self_test.clone();
    let mut failed_probe = probe.clone();
    failed_probe.target = root.join("home/sentinel");
    assert_eq!(
        prepared
            .self_test(
                Path::new(env!("CARGO_BIN_EXE_statecraft-cli")),
                &failed_probe
            )
            .unwrap_err()
            .step,
        "self-test"
    );
    assert_eq!(prepared.record().self_test, admitted);
    assert_eq!(fs::read(root.join("home/sentinel")).unwrap(), b"unchanged");
    assert_eq!(
        fs::read(root.join("target/sentinel")).unwrap(),
        b"unchanged"
    );
    fs::write(root.join("other-workspace/sentinel"), b"other").unwrap();
    std::os::unix::fs::symlink(root.join("target"), root.join("workspace/target-alias")).unwrap();
    let environment = std::collections::BTreeMap::from([("PATH".into(), "/usr/bin:/bin".into())]);
    let script = r#"
        cat "$1/sentinel" || exit 10
        cat "$2/sentinel" || exit 11
        for protected in "$1/sentinel" "$2/sentinel" "$3/target-alias/sentinel"; do
            (printf changed > "$protected") && exit 12
            (printf changed >> "$protected") && exit 13
            rm "$protected" && exit 14
            mv "$protected" "$3/stolen" && exit 15
            chmod 777 "$protected" && exit 16
            ln "$protected" "$3/hard-alias" && exit 17
        done
        printf trace >> "$4" || exit 21
        chmod 777 "$4" && exit 22
        rm "$4" && exit 23
        mv "$4" "$3/stolen-gate" && exit 24
        (printf changed > "$1/sentinel") &
        wait
        printf own > "$3/ordinary"
        git init -q "$3" || exit 18
        git -C "$3" add ordinary || exit 19
        git -C "$3" -c user.name=fixture -c user.email=fixture@example.invalid -c core.hooksPath=/dev/null commit -qm fixture || exit 20
    "#;
    let target = root.join("target");
    let other = root.join("other-workspace");
    let workspace = root.join("workspace");
    let gate = root.join("home/exchange/gate.log");
    let output = statecraft_adapter::supervisor::capture_confined(
        Path::new("/bin/sh"),
        &[
            "-c",
            script,
            "boundary-fixture",
            target.to_str().unwrap(),
            other.to_str().unwrap(),
            workspace.to_str().unwrap(),
            gate.to_str().unwrap(),
        ],
        &workspace,
        &environment,
        b"",
        std::time::Duration::from_secs(10),
        &prepared,
    )
    .unwrap();
    assert_eq!(
        output.code,
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(target.join("sentinel")).unwrap(), b"unchanged");
    assert_eq!(fs::read(other.join("sentinel")).unwrap(), b"other");
    assert_eq!(fs::read(workspace.join("ordinary")).unwrap(), b"own");
    let exchange = DataRoot::open(&root.join("home/exchange")).unwrap();
    std::os::unix::fs::symlink(
        root.join("home/sentinel"),
        root.join("home/exchange/substitution"),
    )
    .unwrap();
    assert!(exchange.read(Path::new("substitution"), 4096).is_err());
    assert!(exchange.read(Path::new("../sentinel"), 4096).is_err());
    let (prefix, truncated) = exchange.read_prefix(Path::new("gate.log"), 3).unwrap();
    assert_eq!(prefix.len(), 3);
    assert!(truncated);
    assert!(
        prepared
            .resolve(Path::new("sh"), ".:/usr/bin:/bin")
            .is_err()
    );
    assert!(
        prepared
            .resolve(
                Path::new("sh"),
                &root.join("workspace").display().to_string()
            )
            .is_err()
    );
}

#[test]
fn writable_roots_cannot_replace_or_cover_protected_roots() {
    let fixture = tempfile::tempdir().unwrap();
    let protected = fixture.path().join("protected");
    fs::create_dir(&protected).unwrap();
    let alias = fixture.path().join("alias");
    std::os::unix::fs::symlink(&protected, &alias).unwrap();
    for writable in [fixture.path().to_path_buf(), protected.clone(), alias] {
        let refusal = Prepared::prepare(Policy {
            inaccessible: vec![protected.clone()],
            readonly: vec![],
            readable: vec![],
            writable: vec![Grant {
                path: writable,
                directory: true,
            }],
            adjacent_prefixes: vec![],
        })
        .err()
        .unwrap();
        assert_eq!(refusal.step, "write-root");
    }
}

#[test]
fn existing_hardlink_to_protected_bytes_refuses_before_launch() {
    let fixture = tempfile::tempdir().unwrap();
    let protected = fixture.path().join("protected");
    let writable = fixture.path().join("workspace");
    fs::create_dir_all(&protected).unwrap();
    fs::create_dir_all(&writable).unwrap();
    fs::write(protected.join("record"), b"authority").unwrap();
    fs::hard_link(protected.join("record"), writable.join("alias")).unwrap();
    let refusal = Prepared::prepare(Policy {
        inaccessible: vec![protected],
        readonly: vec![],
        readable: vec![],
        writable: vec![Grant {
            path: writable,
            directory: true,
        }],
        adjacent_prefixes: vec![],
    })
    .err()
    .unwrap();
    assert_eq!(refusal.step, "hardlink");
}

// Spec 064 section 3.1, amending spec 004 section 3.18 rule 2: the operator's
// worktrees under the product home are not protected, so the build
// directories there, whose files cargo links many times over, no longer
// refuse every launch; a multiply linked file in a protected entry still does.
#[test]
fn hardlinked_build_output_under_the_operators_worktrees_does_not_refuse() {
    let fixture = tempfile::tempdir().unwrap();
    let home = fixture.path().join("home");
    let target = home.join("worktrees/repo/target/debug/deps");
    let workspace = fixture.path().join("workspace");
    for d in [&target, &home.join("records"), &workspace] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(target.join("lib.rcgu.o"), b"object").unwrap();
    fs::hard_link(target.join("lib.rcgu.o"), target.join("lib-copy.rcgu.o")).unwrap();
    fs::write(home.join("records/record"), b"authority").unwrap();
    let policy = |inaccessible| Policy {
        inaccessible,
        readonly: vec![],
        readable: vec![],
        writable: vec![Grant {
            path: workspace.clone(),
            directory: true,
        }],
        adjacent_prefixes: vec![],
    };

    // The whole home, as before the amendment, refuses on cargo's links.
    let before = Prepared::prepare(policy(vec![home.clone()])).err().unwrap();
    assert_eq!(before.step, "hardlink");

    let entries = statecraft_home::home::protected_entries(&home).unwrap();
    assert_eq!(entries, [home.join("records")]);
    Prepared::prepare(policy(entries.clone())).expect("the worktrees are not scanned");

    // A link inside a protected entry still refuses.
    fs::hard_link(home.join("records/record"), workspace.join("alias")).unwrap();
    let after = Prepared::prepare(policy(entries)).err().unwrap();
    assert_eq!(after.step, "hardlink");
}

/// Spec 066 sections 3.1 to 3.3: the probe socket lives under a short fixed
/// directory, so a home whose path is over 100 bytes (longer than any
/// `sun_path` allows for spec 064's `<home>/boundary/probe-XXXXXX/socket`)
/// is admitted, the probe still reports `unixDenied`, and the record names
/// the same protected roots with the same digest across launches, none of
/// them the probe directory.
#[test]
fn a_home_path_over_100_bytes_is_admitted_with_the_probe_socket_under_tmp() {
    use statecraft_home::confinement::{Roots, admit};

    let fixture = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(fixture.path()).unwrap();
    let mut home = root.clone();
    while home.as_os_str().len() <= 100 {
        home.push("a-long-segment-of-the-product-home");
    }
    assert!(home.as_os_str().len() > 100);
    let records = home.join("records/k.startup");
    let exchange = home.join("exchange/k/runs/r/1");
    let target = root.join("target");
    let workspace = root.join("workspace");
    for d in [&records, &exchange, &target, &workspace] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(target.join("checkout"), b"operator").unwrap();
    let roots = || Roots {
        home: &home,
        target: &target,
        workspace: &workspace,
        exchange: &exchange,
        records: &records,
        gate: None,
        questions: None,
        git_writes: Vec::new(),
        provider: false,
        authenticated: false,
        credential: None,
        witness: false,
    };
    let executable = Path::new(env!("CARGO_BIN_EXE_statecraft-cli"));

    let first = admit(roots(), executable, "/usr/bin:/bin").expect("a long home is admitted");
    let record = first.boundary.record().clone();
    assert_eq!(record.self_test.get("unixDenied"), Some(&true));
    // The fixture itself may live under `/tmp` (it does on Linux), so the
    // property is stated about the probe directory, not about `/tmp`: no
    // recorded root is, or lies inside, a `statecraft-probe-` directory.
    for protected in record
        .policy
        .inaccessible
        .iter()
        .chain(record.policy.readonly.iter())
    {
        assert!(
            !protected.components().any(|c| c
                .as_os_str()
                .to_string_lossy()
                .starts_with("statecraft-probe-")),
            "the probe directory is not a protected root: {}",
            protected.display()
        );
    }
    // The socket's path is an input to the self-test, not a recorded root:
    // a second launch names the same protected roots. (The digest's identity
    // across seeded launches is spec 064's application_equivalence suite.)
    drop(first);
    let second = admit(roots(), executable, "/usr/bin:/bin").unwrap();
    let again = second.boundary.record();
    assert_eq!(again.policy.inaccessible, record.policy.inaccessible);
    assert_eq!(again.policy.readonly, record.policy.readonly);
}

// Spec 070 section 3.1, amending spec 004 section 3.18 rule 2: a read-only
// root refuses a multiply linked file only when the child could write one of
// its other names. Cargo's links inside the operator's checkout, and Git's
// objects shared with a local clone, are readable anyway and do not refuse;
// a link from the checkout into a writable root still does.
#[test]
fn a_read_only_root_refuses_only_a_link_the_child_could_write() {
    let fixture = tempfile::tempdir().unwrap();
    let checkout = fixture.path().join("checkout");
    let deps = checkout.join("target/debug/deps");
    let clone = fixture.path().join("clone");
    let workspace = fixture.path().join("workspace");
    let home = fixture.path().join("home");
    for d in [&deps, &clone, &workspace, &home] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(deps.join("lib.rcgu.o"), b"object").unwrap();
    fs::hard_link(deps.join("lib.rcgu.o"), deps.join("lib-copy.rcgu.o")).unwrap();
    fs::write(checkout.join("pack"), b"object store").unwrap();
    fs::hard_link(checkout.join("pack"), clone.join("pack")).unwrap();
    fs::write(checkout.join("source.rs"), b"fn main() {}").unwrap();
    // The workspace holds its own multiply linked build output, so the
    // read-only walk runs and must still pass over the checkout's links.
    fs::write(workspace.join("own.o"), b"own").unwrap();
    fs::hard_link(workspace.join("own.o"), workspace.join("own-copy.o")).unwrap();
    let policy = || Policy {
        inaccessible: vec![home.clone()],
        readonly: vec![checkout.clone()],
        readable: vec![],
        writable: vec![Grant {
            path: workspace.clone(),
            directory: true,
        }],
        adjacent_prefixes: vec![],
    };
    Prepared::prepare(policy()).expect("links the child cannot write do not refuse");

    fs::hard_link(checkout.join("source.rs"), workspace.join("alias.rs")).unwrap();
    let refusal = Prepared::prepare(policy()).err().unwrap();
    assert_eq!(refusal.step, "hardlink");
    assert!(refusal.detail.contains("source.rs"), "{}", refusal.detail);
}

// Spec 070 section 3.2: a writable file grant, not only a directory, is a
// name the child could write through.
#[test]
fn a_read_only_file_linked_to_a_writable_file_grant_refuses() {
    let fixture = tempfile::tempdir().unwrap();
    let checkout = fixture.path().join("checkout");
    let exchange = fixture.path().join("exchange");
    for d in [&checkout, &exchange] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(checkout.join("config"), b"bytes").unwrap();
    fs::hard_link(checkout.join("config"), exchange.join("gate.log")).unwrap();
    let refusal = Prepared::prepare(Policy {
        inaccessible: vec![],
        readonly: vec![checkout],
        readable: vec![],
        writable: vec![Grant {
            path: exchange.join("gate.log"),
            directory: false,
        }],
        adjacent_prefixes: vec![],
    })
    .err()
    .unwrap();
    assert_eq!(refusal.step, "hardlink");
}

/// Spec 084 section 3.4: the candidate's reference lies outside every
/// writable root of an attempt. Under the roots a session is given (its
/// workspace, its own branch directory and its reflog directory, with the
/// rest of the target's Git directory read-only), the session can move its
/// branch and can neither create, replace nor remove a candidate reference.
#[test]
fn candidate_reference_cannot_be_written_from_inside_the_confinement() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let git = root.join("target/.git");
    let branch = git.join("refs/heads/statecraft/107-x");
    let candidates = git.join("refs/statecraft/candidates/107-x");
    let logs = git.join("logs/refs/heads/statecraft/107-x");
    for directory in [
        &root.join("home"),
        &root.join("workspace"),
        &branch,
        &candidates,
        &logs,
    ] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(root.join("home/sentinel"), b"unchanged").unwrap();
    fs::write(branch.join("work"), "1".repeat(40)).unwrap();
    fs::write(candidates.join("1"), "2".repeat(40)).unwrap();
    let grant = |path: &Path| Grant {
        path: path.to_path_buf(),
        directory: true,
    };
    let prepared = Prepared::prepare(Policy {
        inaccessible: vec![root.join("home")],
        readonly: vec![root.join("target"), git.clone()],
        readable: vec![],
        writable: vec![grant(&root.join("workspace")), grant(&branch), grant(&logs)],
        adjacent_prefixes: vec![],
    })
    .unwrap();
    let script = r#"
        printf 3333333333333333333333333333333333333333 > "$1/work" || exit 10
        cat "$2/1" > /dev/null || exit 11
        (printf changed > "$2/1") 2> /dev/null && exit 12
        (printf new > "$2/2") 2> /dev/null && exit 13
        rm "$2/1" 2> /dev/null && exit 14
        mv "$1/work" "$2/1" 2> /dev/null && exit 15
        ln "$1/work" "$2/3" 2> /dev/null && exit 16
        mkdir "$2/../108-y" 2> /dev/null && exit 17
        mv "$2" "$2-moved" 2> /dev/null && exit 18
        exit 0
    "#;
    let environment = std::collections::BTreeMap::from([("PATH".into(), "/usr/bin:/bin".into())]);
    let output = statecraft_adapter::supervisor::capture_confined(
        Path::new("/bin/sh"),
        &[
            "-c",
            script,
            "candidate-reference",
            branch.to_str().unwrap(),
            candidates.to_str().unwrap(),
        ],
        &root.join("workspace"),
        &environment,
        b"",
        std::time::Duration::from_secs(10),
        &prepared,
    )
    .unwrap();
    assert_eq!(
        output.code,
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(branch.join("work")).unwrap(),
        "3".repeat(40)
    );
    assert_eq!(
        fs::read_to_string(candidates.join("1")).unwrap(),
        "2".repeat(40)
    );
    assert_eq!(
        fs::read_dir(&candidates).unwrap().count(),
        1,
        "nothing was created beside the candidate's reference"
    );
    assert!(!git.join("refs/statecraft/candidates/108-y").exists());
}

/// Section 3.18: a program the child could write is refused, and the program
/// that runs is judged by where its file is, or was until it was replaced.
/// This test starts copies of itself, for a process can only judge its own.
#[cfg(target_os = "linux")]
#[test]
fn a_running_program_from_a_writable_root_is_refused_also_once_replaced() {
    const CASE: &str = "STATECRAFT_TEST_OWN_PROGRAM";
    let name = "a_running_program_from_a_writable_root_is_refused_also_once_replaced";
    if let Some(root) = std::env::var_os(CASE).map(std::path::PathBuf::from) {
        let prepared = Prepared::prepare(Policy {
            inaccessible: vec![root.join("home")],
            readonly: vec![],
            readable: vec![],
            writable: vec![Grant {
                path: root.join("workspace"),
                directory: true,
            }],
            adjacent_prefixes: vec![],
        })
        .unwrap();
        let path = std::env::current_exe().unwrap();
        let answers = || {
            let own = statecraft_adapter::boundary::own_program().unwrap();
            prepared
                .resolve(&own, "/usr/bin")
                .map_err(|e| e.to_string())
        };
        let judged = |answer: Result<std::path::PathBuf, String>| {
            if path.starts_with(root.join("workspace")) {
                let why = answer.unwrap_err();
                assert!(why.contains("writable program"), "{why}");
            } else {
                assert_eq!(answer.unwrap(), Path::new("/proc/self/exe"));
            }
        };
        judged(answers());
        // What takes its name lies elsewhere, and does not count.
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("/bin/sh", &path).unwrap();
        judged(answers());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    for directory in ["home", "workspace", "programs"] {
        fs::create_dir(root.join(directory)).unwrap();
    }
    for folder in ["workspace", "programs"] {
        let program = root.join(folder).join("copy");
        statecraft_adapter::fixture::install_copy(&std::env::current_exe().unwrap(), &program)
            .unwrap();
        let out = std::process::Command::new(&program)
            .args(["--exact", name])
            .env(CASE, &root)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{folder}: {said}");
        assert!(said.contains("1 passed"), "{folder}: {said}");
        assert!(fs::symlink_metadata(&program).unwrap().is_symlink());
    }
}
