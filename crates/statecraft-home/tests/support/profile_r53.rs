//! Revision 53 of the two scripts revision 54 changed (spec 207): what
//! revision 54 wrote is taken out, the block of the installer it replaced goes
//! back, and each result is checked against its revision 53 SHA-256, so the
//! fixture returns the original bytes.

use statecraft_environment::digest::digest_bytes;

pub const GATE: &str = "scripts/statecraft/gate.sh";
pub const INSTALL: &str = "scripts/statecraft/install-spec-spine.sh";

/// The templates revision 54 changed and the digests of their revision 53 bodies.
pub const CHANGED: [(&str, &str); 2] = [
    (
        GATE,
        "918c2651d138647d32b923e882496b0f1d4b89a88d54c7e5df5f38900bab3ba6",
    ),
    (
        INSTALL,
        "07d7c4fe794c02926391dc1902db8eea9b3813c85f443a0044b26ff4c603ee0c",
    ),
];

/// The installer's choice of an engine as revision 53 wrote it.
const CHOICE: &str = r#"# Revision 49: on a runner, the released binary, admitted only by its build
# provenance: built by spec-spine's release workflow at this version's own tag,
# from a commit on spec-spine's main. A tag can be moved to any commit; main
# takes only what its gate admitted. A binary that does not verify is refused. Where the release has none for this
# machine, or it cannot be fetched, cargo builds it.
engine=
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) triple=x86_64-unknown-linux-gnu ;;
  Linux-aarch64 | Linux-arm64) triple=aarch64-unknown-linux-gnu ;;
  *) triple= ;;
esac
if [ "${GITHUB_ACTIONS:-}" = true ] && [ -n "$triple" ] && [ -n "${GH_TOKEN:-}" ] && command -v gh > /dev/null 2>&1; then
  source=statecrafting/spec-spine
  asset="spec-spine-v$version-$triple.tar.gz"
  if (cd "$scratch" && gh release download "v$version" --repo "$source" --pattern "$asset"); then
    if ! built=$(cd "$scratch" && gh attestation verify "$asset" --repo "$source" --signer-workflow "$source/.github/workflows/release.yml" --source-ref "refs/tags/v$version" --format json --jq '.[0].verificationResult.signature.certificate.sourceRepositoryDigest'); then
      echo "install-spec-spine.sh: $asset has no build provenance for v$version; it is not used" >&2
      leave 4
    fi
    case "$built" in
      "" | *[!0-9a-f]*) on_main= ;;
      *) on_main=$(gh api "repos/$source/compare/main...$built" --jq .status) || on_main= ;;
    esac
    case "$on_main" in
      identical | behind) ;;
      *)
        echo "install-spec-spine.sh: $asset was built from '$built', which is not shown to be on $source's main; it is not used" >&2
        leave 4 ;;
    esac
    if ! mkdir -p "$scratch/bin" || ! tar -xzf "$scratch/$asset" -C "$scratch/bin" ./spec-spine; then
      echo "install-spec-spine.sh: could not unpack $asset" >&2
      leave 4
    fi
    engine=released
  fi
fi
if [ -z "$engine" ]; then
"#;

/// The text of `body` from `from` up to `to`, taken out, with `put` in its place.
fn swapped(body: &mut String, from: &str, to: &str, put: &str) {
    assert_eq!(body.matches(from).count(), 1, "{from}");
    let start = body.find(from).unwrap();
    let end = start + body[start..].find(to).unwrap_or_else(|| panic!("{to}"));
    body.replace_range(start..end, put);
}

/// `now`, the template or a rendering of it, with revision 53's text put back.
pub fn undone(path: &str, now: &str) -> String {
    let mut body = now.to_string();
    match path {
        GATE => {
            swapped(
                &mut body,
                "    # Revision 54 (spec 207): on a runner, every engine",
                "    fail=0\n",
                "",
            );
            swapped(
                &mut body,
                "        elif [ \"${GITHUB_ACTIONS:-}\" = true ]; then\n",
                "        else\n          root=",
                "",
            );
        }
        INSTALL => {
            swapped(
                &mut body,
                "# Revision 54: on a runner, an engine already",
                "[ -x \"$bin\" ]",
                "if ",
            );
            swapped(
                &mut body,
                "# Revision 49: on a runner, the released",
                "  if ! command -v cargo",
                CHOICE,
            );
            swapped(
                &mut body,
                "if [ \"$runner\" = yes ]; then\n  echo \"spec-spine",
                "fi\n",
                "",
            );
            body.truncate(body.len() - "fi\n".len());
        }
        other => panic!("revision 54 changed no {other}"),
    }
    body
}

/// The registered body of `path` as revision 53 held it, byte for byte.
pub fn before(path: &str, now: &str) -> String {
    let want = CHANGED.iter().find(|(p, _)| *p == path).unwrap().1;
    let body = undone(path, now);
    assert_eq!(digest_bytes(body.as_bytes()), want, "{path}");
    body
}
