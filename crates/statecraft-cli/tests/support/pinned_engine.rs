//! The `spec-spine` this repository pins, for a test whose `init` runs the
//! real engine.
//!
//! The product takes the engine from `PATH` when a project has none of its
//! own. A machine's shared copy moves with whichever project installed it
//! last, so a suite that inherits it judges a release this repository does not
//! pin (spec 031 section 5, 2026-12-25).

use std::ffi::OsString;
use std::path::Path;

/// `PATH` with the repository's own `.bin` first.
pub fn path() -> OsString {
    let bin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.bin")
        .canonicalize()
        .expect("no .bin; run `make tools`. This suite runs the real pinned tool.");
    assert!(
        bin.join("spec-spine").is_file(),
        "no .bin/spec-spine; run `make tools`. This suite runs the real pinned tool."
    );
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&inherited)))
        .expect("a PATH")
}
