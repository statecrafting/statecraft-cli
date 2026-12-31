//! The program a self-test and a watcher start: the one this process runs.

use std::io;
use std::path::PathBuf;

/// What Linux names the file this process runs, whatever its path now holds.
#[cfg(target_os = "linux")]
pub(super) const RUNNING: &str = "/proc/self/exe";

/// The program to start when this process starts itself again.
///
/// On Linux it is the very file this process runs, also after an update has
/// put another in its place. macOS starts a confined program by its path, so
/// there it is whatever that path holds by then.
///
/// A path that is written down for later, or that a new process is to follow
/// across an update, is `std::env::current_exe` and not this.
///
/// # Errors
///
/// When the system does not say. No other path is tried.
pub fn own_program() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_link(RUNNING)?;
        Ok(RUNNING.into())
    }
    #[cfg(not(target_os = "linux"))]
    std::env::current_exe()
}

/// Where the running file is, or was until it was replaced.
#[cfg(target_os = "linux")]
pub(super) fn place() -> Result<PathBuf, super::Refused> {
    let refused = |e| super::Refused::at("program", e);
    let link = std::fs::read_link(RUNNING).map_err(refused)?;
    let running = std::fs::metadata(RUNNING).map_err(refused)?;
    judged(&link, &running).map_err(|why| super::Refused::at("program", why))
}

/// The real path behind `link`, which is what the kernel answers for a running
/// file whose metadata is `running`. A name that cannot be judged is refused.
#[cfg(any(target_os = "linux", test))]
fn judged(link: &std::path::Path, running: &std::fs::Metadata) -> Result<PathBuf, String> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::os::unix::fs::MetadataExt;
    if !link.is_absolute() {
        return Err(format!("{} is no full path", link.display()));
    }
    let named = match std::fs::symlink_metadata(link) {
        // The name still leads to the running file.
        Ok(now) if (now.dev(), now.ino()) == (running.dev(), running.ino()) => link.to_path_buf(),
        // A file whose own name ends in the mark is another file.
        Ok(_) => return Err(format!("{} is another file", link.display())),
        // The kernel adds the mark when the name is gone.
        Err(e) if e.kind() == io::ErrorKind::NotFound => link
            .as_os_str()
            .as_bytes()
            .strip_suffix(b" (deleted)")
            .map(|name| PathBuf::from(std::ffi::OsString::from_vec(name.to_vec())))
            .ok_or_else(|| format!("{} is not there", link.display()))?,
        Err(e) => return Err(format!("{}: {e}", link.display())),
    };
    // The folder says where it is. What has the name now may be a link.
    let (Some(folder), Some(name)) = (named.parent(), named.file_name()) else {
        return Err(format!("{} has no folder", named.display()));
    };
    let folder = std::fs::canonicalize(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_running_file_is_where_its_name_leads_or_led() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let program = root.join("program");
        let marked = root.join("program (deleted)");
        fs::write(&program, "running").unwrap();
        let held = fs::File::open(&program).unwrap();
        let running = held.metadata().unwrap();
        assert_eq!(judged(&program, &running), Ok(program.clone()));

        // Replaced, also by a link to somewhere else: it lay here.
        fs::remove_file(&program).unwrap();
        assert_eq!(judged(&marked, &running), Ok(program.clone()));
        std::os::unix::fs::symlink("/bin/sh", &program).unwrap();
        assert_eq!(judged(&marked, &running), Ok(program.clone()));

        // Without the mark, or with another file of the marked name, nothing
        // says where the running file lay.
        assert!(judged(&program, &running).is_err());
        assert!(judged(&root.join("absent"), &running).is_err());
        fs::write(&marked, "another").unwrap();
        assert!(judged(&marked, &running).is_err());

        assert!(judged(std::path::Path::new("program (deleted)"), &running).is_err());
        assert!(judged(&root.join("no/program (deleted)"), &running).is_err());
    }

    #[test]
    fn a_file_whose_own_name_ends_in_the_mark_is_judged_by_that_name() {
        let dir = tempfile::tempdir().unwrap();
        let marked = fs::canonicalize(dir.path()).unwrap().join("x (deleted)");
        fs::write(&marked, "running").unwrap();
        let running = fs::metadata(&marked).unwrap();
        assert_eq!(judged(&marked, &running), Ok(marked));
    }

    #[test]
    fn the_own_program_is_the_file_this_process_runs() {
        use std::os::unix::fs::MetadataExt;
        let own = fs::metadata(own_program().unwrap()).unwrap();
        let path = fs::metadata(std::env::current_exe().unwrap()).unwrap();
        assert_eq!((own.dev(), own.ino()), (path.dev(), path.ino()));
        #[cfg(target_os = "linux")]
        assert_eq!(own_program().unwrap(), PathBuf::from(RUNNING));
    }
}
