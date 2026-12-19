//! Unpacking the updater archive: a gzipped tar that must hold exactly
//! one app bundle and nothing that could reach outside it.

use std::fs;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, symlink};
use std::path::{Component, Path, PathBuf};

use crate::{BUNDLE_NAME, Reason, Refusal};

/// Most bytes an archive may unpack to.
pub const MAX_UNPACKED_BYTES: u64 = 1024 * 1024 * 1024;
/// Most entries an archive may hold.
pub const MAX_ENTRIES: usize = 50_000;

fn bad(detail: impl Into<String>) -> Refusal {
    Refusal::new(Reason::BadArchive, detail)
}

fn io(what: &str, path: &Path, error: std::io::Error) -> Refusal {
    Refusal::new(
        Reason::Io,
        format!("cannot {what} {}: {error}", path.display()),
    )
}

/// The entry's path as plain components, all of them names, the first
/// of them the bundle. Absolute paths, `..` and `.` inside a path are
/// refused.
fn components(path: &Path) -> Result<Vec<&std::ffi::OsStr>, Refusal> {
    let mut names = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => names.push(name),
            // `./Statecraft.app/...` is how some tars write a relative path.
            Component::CurDir if names.is_empty() => {}
            _ => {
                return Err(bad(format!(
                    "entry {} is not a plain relative path",
                    path.display()
                )));
            }
        }
    }
    match names.first() {
        Some(first) if *first == BUNDLE_NAME => Ok(names),
        Some(_) => Err(bad(format!(
            "entry {} is outside {BUNDLE_NAME}",
            path.display()
        ))),
        None => Err(bad("an entry has no path")),
    }
}

/// Where a symlink at `link` (components from the unpack root) lands
/// when its target is `target`, worked out on names alone. `None` when
/// that is outside the bundle or the target is absolute.
fn link_stays_inside(link: &[&std::ffi::OsStr], target: &Path) -> bool {
    // Start in the directory that holds the link.
    let mut depth = link.len() - 1;
    for component in target.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                // Depth 1 is the bundle itself; going above it leaves.
                if depth <= 1 {
                    return false;
                }
                depth -= 1;
            }
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    depth >= 1
}

/// Refuses when any directory above `path` (inside `root`) is not a real
/// directory, so that nothing is written through a symlink an earlier
/// entry planted.
fn parents_are_real(root: &Path, names: &[&std::ffi::OsStr]) -> Result<PathBuf, Refusal> {
    let mut at = root.to_path_buf();
    for name in &names[..names.len() - 1] {
        at.push(name);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(bad(format!("{} is not a directory", at.display()))),
            Err(_) => {
                fs::DirBuilder::new()
                    .mode(0o755)
                    .create(&at)
                    .map_err(|e| io("create", &at, e))?;
            }
        }
    }
    at.push(names[names.len() - 1]);
    Ok(at)
}

/// Unpacks `bytes` into `root`, which must be empty.
pub fn unpack(bytes: &[u8], root: &Path) -> Result<(), Refusal> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
    let entries = archive
        .entries()
        .map_err(|e| bad(format!("unreadable archive: {e}")))?;
    let mut count = 0usize;
    let mut total = 0u64;
    let mut saw_bundle = false;
    for entry in entries {
        let mut entry = entry.map_err(|e| bad(format!("unreadable archive: {e}")))?;
        count += 1;
        if count > MAX_ENTRIES {
            return Err(bad("the archive has too many entries"));
        }
        let path = entry
            .path()
            .map_err(|e| bad(format!("unreadable entry path: {e}")))?
            .into_owned();
        let names = components(&path)?;
        let kind = entry.header().entry_type();
        let target = parents_are_real(root, &names)?;
        match kind {
            tar::EntryType::Directory => {
                saw_bundle = true;
                match fs::symlink_metadata(&target) {
                    Ok(meta) if meta.is_dir() => {}
                    Ok(_) => return Err(bad(format!("{} appears twice", path.display()))),
                    Err(_) => fs::DirBuilder::new()
                        .mode(0o755)
                        .create(&target)
                        .map_err(|e| io("create", &target, e))?,
                }
            }
            tar::EntryType::Regular => {
                if names.len() < 2 {
                    return Err(bad(format!("{BUNDLE_NAME} is a file")));
                }
                saw_bundle = true;
                let size = entry.header().size().unwrap_or(u64::MAX);
                total = total.saturating_add(size);
                if total > MAX_UNPACKED_BYTES {
                    return Err(bad("the archive unpacks to too much"));
                }
                // Only the owner's execute bit is carried over: no
                // set-uid, no group or world write.
                let executable = entry.header().mode().unwrap_or(0) & 0o100 != 0;
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(if executable { 0o755 } else { 0o644 })
                    .open(&target)
                    .map_err(|e| {
                        if e.kind() == std::io::ErrorKind::AlreadyExists {
                            bad(format!("{} appears twice", path.display()))
                        } else {
                            io("write", &target, e)
                        }
                    })?;
                let written = std::io::copy(&mut (&mut entry).take(size), &mut file)
                    .map_err(|e| bad(format!("unreadable entry {}: {e}", path.display())))?;
                if written != size {
                    return Err(bad(format!("{} is cut short", path.display())));
                }
            }
            tar::EntryType::Symlink => {
                if names.len() < 2 {
                    return Err(bad(format!("{BUNDLE_NAME} is a symlink")));
                }
                let link = entry
                    .link_name()
                    .map_err(|e| bad(format!("unreadable link target: {e}")))?
                    .ok_or_else(|| bad("a symlink without a target"))?
                    .into_owned();
                if !link_stays_inside(&names, &link) {
                    return Err(bad(format!(
                        "symlink {} points outside the bundle",
                        path.display()
                    )));
                }
                symlink(&link, &target).map_err(|e| {
                    if e.kind() == std::io::ErrorKind::AlreadyExists {
                        bad(format!("{} appears twice", path.display()))
                    } else {
                        io("link", &target, e)
                    }
                })?;
            }
            tar::EntryType::Link => {
                return Err(bad(format!("{} is a hard link", path.display())));
            }
            other => {
                return Err(bad(format!(
                    "{} is of a kind that is not accepted ({other:?})",
                    path.display()
                )));
            }
        }
    }
    if !saw_bundle || !root.join(BUNDLE_NAME).is_dir() {
        return Err(bad(format!("the archive holds no {BUNDLE_NAME}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn names(path: &str) -> Vec<&OsStr> {
        Path::new(path).iter().collect()
    }

    #[test]
    fn symlinks_are_followed_on_names_alone() {
        let inside = |link: &str, target: &str| link_stays_inside(&names(link), Path::new(target));
        // A framework's usual links.
        assert!(inside(
            "Statecraft.app/Contents/Frameworks/X.framework/Versions/Current",
            "A"
        ));
        assert!(inside(
            "Statecraft.app/Contents/Frameworks/X.framework/X",
            "Versions/Current/X"
        ));
        assert!(inside("Statecraft.app/Contents/a/b", "../c"));
        assert!(inside("Statecraft.app/Contents/a/b", "../../Contents/x"));
        // Up to the bundle itself is still inside.
        assert!(inside("Statecraft.app/Contents/a", "../Contents"));
        // Out of it.
        assert!(!inside("Statecraft.app/a", "../x"));
        assert!(!inside("Statecraft.app/Contents/a", "../../x"));
        assert!(!inside("Statecraft.app/Contents/a", "../../../etc/passwd"));
        assert!(!inside("Statecraft.app/Contents/a", "/etc/passwd"));
        assert!(!inside("Statecraft.app/Contents/a", "b/../../../x"));
    }

    #[test]
    fn entry_paths_must_be_plain_and_under_the_bundle() {
        let ok = |path: &str| components(Path::new(path)).is_ok();
        assert!(ok("Statecraft.app"));
        assert!(ok("Statecraft.app/Contents/Info.plist"));
        assert!(ok("./Statecraft.app/Contents"));
        assert!(!ok("/Statecraft.app/Contents"));
        assert!(!ok("Statecraft.app/../x"));
        assert!(!ok("../Statecraft.app"));
        assert!(!ok("Other.app/Contents"));
        assert!(!ok("._Statecraft.app"));
        assert!(!ok("Statecraft.app/./x/../../y"));
        assert!(!ok(""));
    }
}
