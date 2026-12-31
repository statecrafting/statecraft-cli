//! Spec 211 section 3.2: the commit a release was built from, fixed here.
//!
//! Only the three variables are read, never the checkout: a tree can hold
//! changes no commit has.

#[path = "src/release_commit.rs"]
mod release_commit;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/release_commit.rs");
    let [ref_type, repository, sha] =
        ["GITHUB_REF_TYPE", "GITHUB_REPOSITORY", "GITHUB_SHA"].map(|name| {
            println!("cargo:rerun-if-env-changed={name}");
            std::env::var(name).ok()
        });
    let commit =
        release_commit::release_commit(ref_type.as_deref(), repository.as_deref(), sha.as_deref())
            .unwrap_or_else(|e| panic!("{e}"));
    // Always set, so a value of this name in the environment never counts.
    println!(
        "cargo:rustc-env=STATECRAFT_RELEASE_COMMIT={}",
        commit.unwrap_or_default()
    );
}
