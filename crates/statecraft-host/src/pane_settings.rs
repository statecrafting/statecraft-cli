//! The settings file a pane's tool is started with (spec 194 section 3.4): one
//! for each pane, in the host directory, kept while the pane is listed. It is
//! no file of the person's and none of the repository's.

use crate::dir::HostDir;
use crate::pane;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// A file this young may belong to a pane that is not listed yet.
const STARTING: Duration = Duration::from_secs(60);

fn name(id: &str) -> String {
    format!("pane-{id}.json")
}

/// Write the settings of pane `id`, and answer where they are.
///
/// # Errors
/// What is wrong with the host directory or the file.
pub fn write(dir: &HostDir, id: &str, settings: &[u8]) -> Result<PathBuf, String> {
    if !pane::is_id(id) {
        return Err("the pane's id cannot be used".into());
    }
    dir.ensure()?;
    let path = dir.file(&name(id));
    crate::write_owner_only(&path, settings).map_err(|e| format!("{}: {e}", name(id)))?;
    Ok(path)
}

/// Remove the settings of pane `id`.
pub fn remove(dir: &HostDir, id: &str) {
    if pane::is_id(id) {
        let _ = std::fs::remove_file(dir.file(&name(id)));
    }
}

/// Remove the settings of every pane that is not among `listed`.
pub fn sweep(dir: &HostDir, listed: &[pane::Pane]) {
    let Ok(entries) = std::fs::read_dir(dir.root()) else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.file_name();
        let id = file
            .to_str()
            .and_then(|n| n.strip_prefix("pane-")?.strip_suffix(".json"))
            .filter(|id| pane::is_id(id) && listed.iter().all(|p| p.id != *id));
        let age = |written: SystemTime| written.elapsed().unwrap_or_default();
        let old = || entry.metadata().and_then(|m| m.modified()).map(age);
        if let Some(id) = id
            && old().is_ok_and(|age| age > STARTING)
        {
            remove(dir, id);
        }
    }
}
