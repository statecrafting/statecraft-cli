//! A stand-in for `launchctl`, first on a child's `PATH`, so that no test asks
//! about a login item of the machine it runs on.

use std::path::Path;
use std::process::Command;

/// `bin/launchctl` under `home`, answering that this product's own item is
/// loaded and the prototype's is not. The answer is the same whether or not
/// the machine has the application installed. Its value is the child's `PATH`.
pub fn path(home: &Path) -> String {
    let bin = home.join("bin");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    // Written once: a child of this home may be running it.
    if bin.join("launchctl").exists() {
        return path;
    }
    let script = r#"#!/bin/sh
case "$1 $2" in
  "print gui/"*/ing.statecraft.app.worker)
    printf '%s = {\n\targuments = {\n\t\tstatecraft-host-worker\n\t\thost\n\t\trun\n\t}\n}\n' "$2" ;;
  *) echo "Could not find service" >&2; exit 113 ;;
esac
"#;
    // Written by a child, so no other test's child inherits a descriptor open
    // for writing while this is executed (the Linux ETXTBSY race).
    let wrote = Command::new("/bin/sh")
        .args([
            "-c",
            r#"mkdir -p "$1" && printf '%s' "$2" > "$1/launchctl" && chmod 755 "$1/launchctl""#,
            "sh",
            bin.to_str().unwrap(),
            script,
        ])
        .status()
        .unwrap();
    assert!(wrote.success());
    path
}
