//! Revision 35 of the four scripts revision 36 changed (spec 113): each is
//! the registered template with revision 36's edits undone, and is checked
//! against the SHA-256 of the template as main held it at c1c365599, so what
//! this returns is revision 35's body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

/// The templates revision 36 changed, with the digest of each one's revision
/// 35 body.
pub const CHANGED: [(&str, &str); 4] = [
    (
        "scripts/statecraft/guard-policy-files.sh",
        "14d56b06b87ed2b70ddbfa62baacf1900fb21d5cb15ac40d60d75285e4f722f6",
    ),
    (
        "scripts/statecraft/ai-review.sh",
        "2d01670fda246f5c334e6e94b3d9954a39cc638c8f4a66453fa4ea2c5255aefd",
    ),
    (
        "scripts/statecraft/ci-gate.sh",
        "eb2eb58df87bdbd737519657fda6305878e1c4ebc2ceac025e5ca370085e64fc",
    ),
    (
        "scripts/statecraft/verify-action-pins.sh",
        "22a22d411df6c3b78d8f18e605b925992707d288d1972b3e47b845294d4d4ac9",
    ),
];

const DRAINED: &str = "# Revision 36 (spec 113): no pipe here has a reader that stops before its
# writer has written everything, so no writer meets a closed pipe and none
# reports a write error, whatever the caller's SIGPIPE disposition. A reader
# that answers early, an awk program that exits at its first match, runs
# under drained, which then reads the rest of its input; a membership test is
# listed, which reads no pipe at all.
drained() {
  drained_rc=0
  \"$@\" || drained_rc=$?
  cat > /dev/null
  return \"$drained_rc\"
}
nl='
'
# listed <line> <text>: whether one line of text is exactly line.
listed() {
  case \"$nl$2$nl\" in
    *\"$nl$1$nl\"*) return 0 ;;
  esac
  return 1
}

";

/// Revision 36's text and revision 35's, per template, each found exactly
/// once.
fn edits(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        "scripts/statecraft/guard-policy-files.sh" => vec![
            (DRAINED, ""),
            (
                "  # shellcheck disable=SC2016 # run under drained (spec 113)\n  declared=$(git show \"$merge_base:spec-spine.toml\" | drained awk '",
                "  declared=$(git show \"$merge_base:spec-spine.toml\" | awk '",
            ),
            (
                "  # shellcheck disable=SC2016 # run under drained (spec 113)\n  git show \"$head:Cargo.toml\" 2> /dev/null | drained awk '",
                "  git show \"$head:Cargo.toml\" 2> /dev/null | awk '",
            ),
            (
                "# shellcheck disable=SC2329 # run under drained (spec 113)\npinned_version() {",
                "pinned_version() {",
            ),
            (
                "if listed 'spec-spine.toml' \"$changed\" \\",
                "if printf '%s\\n' \"$changed\" | grep -qx 'spec-spine.toml' \\",
            ),
            (
                "  pin=$(git show \"$head:spec-spine.toml\" | drained pinned_version)",
                "  pin=$(git show \"$head:spec-spine.toml\" | pinned_version)",
            ),
            (
                "# shellcheck disable=SC2329 # run under drained (spec 113)\ncheck_manifest() {",
                "check_manifest() {",
            ),
            (
                "    out=$(git show \"$head:$p\" | drained check_manifest \"${p%/Cargo.toml}\") || continue",
                "    out=$(git show \"$head:$p\" | check_manifest \"${p%/Cargo.toml}\") || continue",
            ),
            (
                "      if listed \"$t\" \"$candidates\"; then continue; fi",
                "      if printf '%s\\n' \"$candidates\" | grep -qxF \"$t\"; then continue; fi",
            ),
            (
                "  # Every line is read, so the writer never meets a closed pipe (spec 113).\n  [ -n \"$policy_paths\" ] || continue",
                "  [ -n \"$policy_paths\" ] || break",
            ),
            (
                "  # shellcheck disable=SC2016 # run under drained (spec 113)\n  if git show \"$head:$p\" | drained env POLICY=\"$policy_paths\" awk '",
                "  if git show \"$head:$p\" | POLICY=\"$policy_paths\" awk '",
            ),
            (
                "    # shellcheck disable=SC2016 # run under drained (spec 113)\n    git show \"$merge_base:$p\" | drained env SPEC=\"$p\" POLICY=\"$policy_paths\" awk '",
                "    git show \"$merge_base:$p\" | SPEC=\"$p\" POLICY=\"$policy_paths\" awk '",
            ),
        ],
        "scripts/statecraft/ai-review.sh" => vec![
            (
                "    # Revision 36 (spec 113): read from a here-string, not a pipe, so no
    # writer meets the closed pipe of a grep that stopped at the match.
    if [ -n \"$thread\" ] && grep -qF -- \"$marker\" <<< \"$thread\"; then",
                "    if [ -n \"$thread\" ] && printf '%s\\n' \"$thread\" | grep -F -- \"$marker\" > /dev/null; then",
            ),
            (
                "    # A refusal outranks a transient signal. Revision 36 (spec 113): each
    # test reads a here-string, not a pipe, so no writer meets the closed
    # pipe of a grep that stopped at its first match; the network test is
    # the lines that name an errno, then those that also name the context.
    net=\"$(grep -iE \"$NET_ERRNO_RE\" <<< \"$err\" || true)\"
    if grep -qiE \"$REFUSAL_RE\" <<< \"$err\"; then",
                "    # A refusal outranks a transient signal.
    if printf '%s\\n' \"$err\" | grep -qiE \"$REFUSAL_RE\"; then",
            ),
            (
                "    if grep -qiE \"$TRANSIENT_RE\" <<< \"$err\" \\
      || grep -qiE \"$NET_CONTEXT_RE\" <<< \"$net\"; then",
                "    if printf '%s\\n' \"$err\" | grep -qiE \"$TRANSIENT_RE\" \\
      || printf '%s\\n' \"$err\" | grep -iE \"$NET_ERRNO_RE\" | grep -qiE \"$NET_CONTEXT_RE\"; then",
            ),
        ],
        "scripts/statecraft/ci-gate.sh" => vec![
            (
                "    # Revision 36 (spec 113): every reader of the log reads it to the end,
    # and the annotation's first line is taken without a pipe.
",
                "",
            ),
            (
                "        | cut -c1-300 | sed -n '1,5p')\"",
                "        | cut -c1-300 | head -n 5)\"",
            ),
            (
                "      first=\"${lines%%$'\\n'*}\"",
                "      first=\"$(printf '%s\\n' \"$lines\" | head -n 1)\"",
            ),
        ],
        "scripts/statecraft/verify-action-pins.sh" => vec![
            (
                "# Revision 36 (spec 113): the list is a here-document, not a pipe, so an
# early exit 4 leaves no writer to meet a closed pipe.
rc=0
(
found=0",
                "rc=0
printf '%s\\n' \"$files\" | {
found=0",
            ),
            (
                "[ \"$found\" -eq 0 ] || exit 1
) << FILES || rc=$?
$files
FILES",
                "[ \"$found\" -eq 0 ] || exit 1
} || rc=$?",
            ),
        ],
        other => panic!("revision 36 did not change {other}"),
    }
}

/// Revision 35's body of `path`, from revision 36's `body`.
pub fn before(path: &str, body: &str) -> String {
    let mut text = body.to_string();
    for (new, old) in edits(path) {
        assert_eq!(text.matches(new).count(), 1, "{path}: {new}");
        text = text.replacen(new, old, 1);
    }
    assert!(!text.contains("spec 113"), "{path}");
    let want = CHANGED
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, d)| *d)
        .unwrap();
    assert_eq!(digest_bytes(text.as_bytes()), want, "{path}: revision 35");
    text
}
