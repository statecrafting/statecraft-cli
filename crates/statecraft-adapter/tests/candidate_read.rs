//! Spec 081 sections 3.3 to 3.6: what a snapshot leaves out is never opened,
//! counts toward no bound and refuses nothing; what it reads is bounded, and
//! a refusal names the bound.

use statecraft_adapter::boundary::{DataRoot, Excluded, FILE_BYTE_BOUND, TOTAL_BYTE_BOUND};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn sparse(path: &Path, length: u64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::File::create(path)
        .unwrap()
        .set_len(length)
        .unwrap();
}

fn fifo(path: &Path) {
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}

/// Exclude every entry named `out`, wherever it is.
fn out(path: &Path, _directory: bool) -> std::io::Result<bool> {
    Ok(path.file_name().is_some_and(|name| name == "out"))
}

fn nested(root: &Path, top: &str, levels: usize) -> PathBuf {
    let mut path = root.join(top);
    for _ in 1..levels {
        path.push("d");
    }
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn an_excluded_directory_over_the_total_byte_bound_is_measured_and_not_read() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("kept.txt"), "kept").unwrap();
    let big = 2 * TOTAL_BYTE_BOUND as u64;
    sparse(&root.path().join("out/debug/big"), big);
    std::fs::write(root.path().join("out/small"), "12345").unwrap();
    // Never opened: a file nobody may read and a pipe that would block.
    std::fs::write(root.path().join("out/sealed"), "123").unwrap();
    std::fs::set_permissions(
        root.path().join("out/sealed"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    fifo(&root.path().join("out/pipe"));
    std::fs::create_dir(root.path().join("out/empty")).unwrap();

    let (read, excluded) = DataRoot::open(root.path())
        .unwrap()
        .snapshot_excluding(&mut out)
        .unwrap();
    assert_eq!(
        read.keys().collect::<Vec<_>>(),
        [Path::new("kept.txt")],
        "only what is not excluded is read"
    );
    assert_eq!(
        excluded,
        Excluded {
            entries: 4,
            bytes: big + 5 + 3,
            complete: true
        }
    );
}

#[test]
fn an_excluded_link_is_one_entry_of_zero_bytes_and_is_not_followed() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("large"), vec![0u8; 4096]).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("out")).unwrap();
    let mut asked = Vec::new();
    let (read, excluded) = DataRoot::open(root.path())
        .unwrap()
        .snapshot_excluding(&mut |path, directory| {
            asked.push((path.to_path_buf(), directory));
            out(path, directory)
        })
        .unwrap();
    assert!(read.is_empty());
    // A link is never a directory to the caller's rules.
    assert_eq!(asked, [(PathBuf::from("out"), false)]);
    assert_eq!(
        excluded,
        Excluded {
            entries: 1,
            bytes: 0,
            complete: true
        }
    );
}

#[test]
fn nothing_excluded_reads_everything_and_counts_zero() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("sub")).unwrap();
    std::fs::write(root.path().join("sub/a"), "a").unwrap();
    std::os::unix::fs::symlink("sub/a", root.path().join("link")).unwrap();
    let held = DataRoot::open(root.path()).unwrap();
    let (read, excluded) = held.snapshot_excluding(&mut |_, _| Ok(false)).unwrap();
    assert_eq!(read, held.snapshot().unwrap());
    assert_eq!(read[Path::new("link")], (0o120000, b"sub/a".to_vec()));
    assert_eq!(
        excluded,
        Excluded {
            entries: 0,
            bytes: 0,
            complete: true
        }
    );
}

#[test]
fn a_file_over_its_bound_that_is_not_excluded_refuses_naming_the_bound() {
    let root = tempfile::tempdir().unwrap();
    sparse(&root.path().join("stray.bin"), FILE_BYTE_BOUND as u64 + 1);
    let error = DataRoot::open(root.path())
        .unwrap()
        .snapshot_excluding(&mut out)
        .unwrap_err()
        .to_string();
    assert!(error.contains("file byte bound of 64 MiB"), "{error}");
    assert!(error.contains("stray.bin"), "{error}");
}

#[test]
fn a_nonregular_entry_that_is_not_excluded_still_refuses() {
    let root = tempfile::tempdir().unwrap();
    fifo(&root.path().join("pipe"));
    let error = DataRoot::open(root.path())
        .unwrap()
        .snapshot_excluding(&mut out)
        .unwrap_err()
        .to_string();
    assert!(error.contains("nonregular"), "{error}");
}

#[test]
fn depth_refuses_what_is_read_and_only_marks_what_is_measured() {
    // 130 levels below an excluded directory: measured as far as level 128,
    // reported incomplete, and no refusal.
    let root = tempfile::tempdir().unwrap();
    let deepest = nested(root.path(), "out", 130);
    std::fs::write(deepest.join("leaf"), "x").unwrap();
    std::fs::write(root.path().join("out/near"), "12").unwrap();
    let (_, excluded) = DataRoot::open(root.path())
        .unwrap()
        .snapshot_excluding(&mut out)
        .unwrap();
    assert_eq!(
        excluded,
        Excluded {
            entries: 1,
            bytes: 2,
            complete: false
        }
    );

    // The same depth in the candidate is a refusal that names the bound.
    let root = tempfile::tempdir().unwrap();
    let deepest = nested(root.path(), "in", 130);
    std::fs::write(deepest.join("leaf"), "x").unwrap();
    let error = DataRoot::open(root.path())
        .unwrap()
        .snapshot_excluding(&mut out)
        .unwrap_err()
        .to_string();
    assert!(error.contains("depth bound of 128 levels"), "{error}");
}

#[test]
fn a_question_that_cannot_be_answered_ends_the_read() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a"), "a").unwrap();
    let error = DataRoot::open(root.path())
        .unwrap()
        .snapshot_excluding(&mut |_, _| Err(std::io::Error::other("no answer")))
        .unwrap_err()
        .to_string();
    assert_eq!(error, "no answer");
}

/// Spec 084 section 3.2: the read reports what a tree entry needs. A regular
/// file is `100644`, or `100755` when its owner may execute it and whatever
/// the group and other bits say; a link is `120000` and its link text.
#[test]
fn entry_kind_a_file_carries_its_tree_mode_and_a_link_its_text() {
    let root = tempfile::tempdir().unwrap();
    for (name, mode) in [
        ("plain", 0o644),
        ("owner", 0o744),
        ("others", 0o655),
        ("all", 0o755),
    ] {
        std::fs::write(root.path().join(name), name).unwrap();
        std::fs::set_permissions(
            root.path().join(name),
            std::fs::Permissions::from_mode(mode),
        )
        .unwrap();
    }
    std::os::unix::fs::symlink("../elsewhere", root.path().join("link")).unwrap();
    std::fs::create_dir(root.path().join("empty")).unwrap();
    let read = DataRoot::open(root.path()).unwrap().snapshot().unwrap();
    let modes: Vec<(&str, u32)> = read
        .iter()
        .map(|(path, (mode, _))| (path.to_str().unwrap(), *mode))
        .collect();
    assert_eq!(
        modes,
        [
            ("all", 0o100755),
            ("link", 0o120000),
            ("others", 0o100644),
            ("owner", 0o100755),
            ("plain", 0o100644),
        ],
        "an empty directory adds nothing"
    );
    assert_eq!(read[Path::new("link")].1, b"../elsewhere");
}

/// Spec 084 section 3.2: an entry of a kind no tree holds ends the read, and
/// the refusal names the kind and the path.
#[test]
fn entry_kind_a_socket_or_a_pipe_refuses_naming_its_path() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("sub")).unwrap();
    fifo(&root.path().join("sub/queue"));
    let refused = DataRoot::open(root.path())
        .unwrap()
        .snapshot()
        .unwrap_err()
        .to_string();
    assert!(refused.contains("nonregular entry (pipe)"), "{refused}");
    assert!(refused.contains("sub/queue"), "{refused}");

    std::fs::remove_file(root.path().join("sub/queue")).unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(root.path().join("sub/s")).unwrap();
    let refused = DataRoot::open(root.path())
        .unwrap()
        .snapshot()
        .unwrap_err()
        .to_string();
    assert!(refused.contains("nonregular entry (socket)"), "{refused}");
    assert!(refused.contains("sub/s"), "{refused}");
}
