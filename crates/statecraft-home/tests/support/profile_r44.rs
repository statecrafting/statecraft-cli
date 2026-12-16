//! Revision 44 of the one template revision 45 changed (spec 158): the
//! registered `gate.sh` with revision 45's edge reading taken out and the
//! ratification loop it rewrote put back, by exact string swaps, checked
//! against the SHA-256 of the template as revision 44 held it, so what this
//! returns is revision 44's body byte for byte, not an approximation.

use statecraft_environment::digest::digest_bytes;

const GATE: &str = "scripts/statecraft/gate.sh";

/// The template revision 45 changed, with the digest of its revision 44
/// body.
pub const CHANGED: [(&str, &str); 1] = [(
    GATE,
    "14d5bfbef102c172276e0c86768509aaf0ffecf5712603fed8e8216f83bcceee",
)];

/// Revision 45's comment on the rule it adds.
const COMMENT: &str = r#"# Revision 45 (spec 158): a draft that owns the path only by `extends` is a
# finding only when the change also changes that draft's spec.md, the one
# route its own code could land by; otherwise the approved owners' coupling
# governs the path. Each owner record's edge is its typed `edge` member when
# spec-spine gives one, else establishes for a floor record and its claim's
# trailing (establishes) or (extends) for a unit record; a record whose edge
# cannot be read is treated as establishes.
"#;

/// Revision 45's read of each draft's spec.md path.
const DRAFT_SPECS: &str = r#"  jq -r '(.items // [])[] | select(.status == "draft") | [.id, (.specPath // "" | tostring)] | @tsv' "$rt/statecraft-registry.json" > "$rt/statecraft-draft-specs"
"#;

/// Revision 45's loop over a path's owners.
const LOOP_R45: &str = r#"    jq -r '(.owners // [])[] | [.specId, (
        if .edge != null then
          (if .edge == "establishes" or .edge == "extends" then .edge else "unreadable" end)
        elif .kind == "floor" then "establishes"
        elif (.claim | type) == "string" and (.claim | endswith(" (extends)")) then "extends"
        elif (.claim | type) == "string" and (.claim | endswith(" (establishes)")) then "establishes"
        else "unreadable" end)] | @tsv' "$rt/statecraft-owner.json" > "$rt/statecraft-owner-edges"
    for id in $(cut -f1 "$rt/statecraft-owner-edges" | sort -u); do
      grep -qxF -- "$id" "$rt/statecraft-drafts" || continue
      edges=$(awk -F '\t' -v id="$id" '$1 == id { print $2 }' "$rt/statecraft-owner-edges" | sort -u)
      if [ "$edges" = extends ]; then
        spec=$(awk -F '\t' -v id="$id" '$1 == id && !seen { print $2; seen = 1 }' "$rt/statecraft-draft-specs")
        if [ -z "$spec" ]; then
          echo "gate.sh: $path is owned by $id, which is draft, by extends, and the registry names no spec.md for it, so whether this change also changes it cannot be read: the owner ratifies it (status: approved) before this change merges" >&2
          unratified=1
        elif grep -qxF -- "$spec" "$1"; then
          echo "gate.sh: $path is owned by $id, which is draft, by extends, and this change also changes $spec: a draft's own code waits for its ratification (status: approved), with the owner exception, before it merges" >&2
          unratified=1
        else
          echo "$path: $id is draft and owns it only by extends, and $spec is unchanged: the approved owners' coupling governs it"
        fi
      else
        case "$edges" in
          *establishes*) edge=establishes ;;
          *) edge="an edge that cannot be read, treated as establishes" ;;
        esac
        echo "gate.sh: $path is owned by $id, which is draft, by $edge: the owner ratifies it (status: approved) in this pull request, with the owner exception, before this change merges" >&2
"#;

/// Revision 44's loop over a path's owners.
const LOOP_R44: &str = r#"    for id in $(jq -r '(.owners // [])[].specId' "$rt/statecraft-owner.json" | sort -u); do
      if grep -qxF -- "$id" "$rt/statecraft-drafts"; then
        echo "gate.sh: $path is owned by $id, which is draft: the owner ratifies it (status: approved) in this pull request, with the owner exception, before this change merges" >&2
"#;

/// Replace `new` with `old`, once.
fn swap(body: &mut String, new: &str, old: &str) {
    assert_eq!(body.matches(new).count(), 1, "{new}");
    *body = body.replacen(new, old, 1);
}

/// Revision 44's body of `path`, from revision 45's `body`.
pub fn before(path: &str, body: &str) -> String {
    assert_eq!(path, GATE, "revision 45 did not change {path}");
    let mut text = body.to_string();
    swap(&mut text, COMMENT, "");
    swap(&mut text, DRAFT_SPECS, "");
    swap(&mut text, LOOP_R45, LOOP_R44);
    assert!(!text.contains("spec 158"), "{path}");
    assert_eq!(
        digest_bytes(text.as_bytes()),
        CHANGED[0].1,
        "{path}: revision 44"
    );
    text
}
