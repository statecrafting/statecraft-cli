//! Revision 49 of the five templates revision 50 changed (spec 169 V-1):
//! exact string swaps restore each template, checked against its revision
//! 49 SHA-256, so the fixture returns the original bytes.

use statecraft_environment::digest::digest_bytes;

const REVIEW: &str = "scripts/statecraft/ai-review.sh";
const GATE: &str = "scripts/statecraft/ci-gate.sh";
const CHECKS: &str = "scripts/statecraft/gate.sh";
const GUARD: &str = "scripts/statecraft/guard-policy-files.sh";
const WORKFLOW: &str = ".github/workflows/statecraft-ci.yml";

/// The templates revision 50 changed and the digests of their revision 49 bodies.
pub const CHANGED: [(&str, &str); 5] = [
    (
        REVIEW,
        "20758917d59801d20871cc981780bb86fb42837df78fabcc3286d411a9745108",
    ),
    (
        GATE,
        "1d472b9ba73d460e840b78fb824ac95d7b84aa92f47ca0fb261f391a4094dd8e",
    ),
    (
        CHECKS,
        "d99eb6735f2076363458a506fe11293dbe896174072eaba9ed826c32c0ae8336",
    ),
    (
        GUARD,
        "74607bbefd268dc07d1356d2e3a31eba10ca16947db10c37df6afbb6c747e21a",
    ),
    (
        WORKFLOW,
        "d624968b3cf7116414c197199569598baf1525a005f610d9590f1c18ca7e43a3",
    ),
];

/// Revision 50's text and revision 49's, each found exactly once, in order.
fn swaps(path: &str) -> Vec<(&'static str, &'static str)> {
    match path {
        REVIEW => vec![(
            r###"  pathspec+=(":(exclude)${prefix}")
done < "$TMPD/exclude-prefixes"
set +f
# Revision 50: a submodule entry is part of the change whatever .gitmodules says
# of it, so every diff names --ignore-submodules=none.
range=(--no-renames --ignore-submodules=none "${BASE_SHA}...${HEAD_SHA}")
# Revision 49: git reads attributes at the base. The candidate's own could mark
# a source file binary, and the reviewer would be shown no line of it.
# Git before 2.41 ignores the variable without a word, so it is refused.
"###,
            r###"  pathspec+=(":(exclude)${prefix}")
done < "$TMPD/exclude-prefixes"
set +f
range=(--no-renames "${BASE_SHA}...${HEAD_SHA}")
# Revision 49: git reads attributes at the base. The candidate's own could mark
# a source file binary, and the reviewer would be shown no line of it.
# Git before 2.41 ignores the variable without a word, so it is refused.
"###,
        )],
        GATE => vec![
            // Spec 172's parts, which render empty where nothing is declared.
            ("{{sc:cell_acts.functions}}", ""),
            ("{{sc:cell_acts.pull_request}}", ""),
            ("{{sc:cell_acts.merge_group}}", ""),
            (
                r###"# verify-required, with user verification (0x04) as well. A signature whose
# blob it cannot read to that byte admits nothing.
#
# The owner's act may also be content-bound (revision 50, spec 169): a
# version 2 statement names the repository, the pull request, its base branch
# and a digest of the change the gate computes itself, so a rebase that keeps
# the change keeps the act. Its signature is read from a statecraft-owner-act
# check run's output on the head or from a comment; who posted either, the
# run's conclusion and title, and any statement or digest a record carries
# are never read. Only a pinned signer's signature over the statement the
# gate builds admits the act.
#
# Inputs, all from the environment: NEEDS_JSON (toJSON(needs)), EVENT_NAME,
# HEAD_SHA, BASE_SHA (the pull request base, or the push's previous head),
# HEAD_REF (the pull request head ref; empty on push). On merge_group also
# GROUP_HEAD_REF (the queue branch, `.../pr-<n>-<sha>`), REPO and GH_TOKEN,
# which read the recorded review through the API. On pull_request the pull
# request's number is read from GITHUB_REF (refs/pull/<n>/merge), and its base
# branch from GITHUB_BASE_REF, both of which the runner sets.
#
# The family exit contract (revision 7): 0 passed, 1 blocked (a finding), 2
# refused (a precondition the gate cannot judge past), 3 usage (an input is
"###,
                r###"# verify-required, with user verification (0x04) as well. A signature whose
# blob it cannot read to that byte admits nothing.
#
# Inputs, all from the environment: NEEDS_JSON (toJSON(needs)), EVENT_NAME,
# HEAD_SHA, BASE_SHA (the pull request base, or the push's previous head),
# HEAD_REF (the pull request head ref; empty on push). On merge_group also
# GROUP_HEAD_REF (the queue branch, `.../pr-<n>-<sha>`), REPO and GH_TOKEN,
# which read the recorded review through the API. On pull_request the pull
# request's number is read from GITHUB_REF (refs/pull/<n>/merge), which the
# runner sets.
#
# The family exit contract (revision 7): 0 passed, 1 blocked (a finding), 2
# refused (a precondition the gate cannot judge past), 3 usage (an input is
"###,
            ),
            (
                r###"  # Revision 49: a move is a deletion and an addition, and a name outside
  # ASCII is itself. A name git still quotes (a control character, a quote or
  # a backslash) matches no pattern here, so it asks for the owner too.
  git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "${BASE_SHA}...${HEAD_SHA}" | sort -u > "$work/changed"
  {
    comm -12 "$work/authority-set" "$work/changed"
    grep '^scripts/statecraft/' "$work/changed" || true
"###,
                r###"  # Revision 49: a move is a deletion and an addition, and a name outside
  # ASCII is itself. A name git still quotes (a control character, a quote or
  # a backslash) matches no pattern here, so it asks for the owner too.
  git -c core.quotePath=false diff --no-renames --name-only "${BASE_SHA}...${HEAD_SHA}" | sort -u > "$work/changed"
  {
    comm -12 "$work/authority-set" "$work/changed"
    grep '^scripts/statecraft/' "$work/changed" || true
"###,
            ),
            (
                r###"case "$BASE_SHA" in
  "" | 0000000000000000000000000000000000000000) ;;
  *)
    git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "${BASE_SHA}...${HEAD_SHA}" > "$work/changed-all"
    while IFS= read -r path; do
      case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
      after="$(status_at "$HEAD_SHA" "$path")"
"###,
                r###"case "$BASE_SHA" in
  "" | 0000000000000000000000000000000000000000) ;;
  *)
    git -c core.quotePath=false diff --no-renames --name-only "${BASE_SHA}...${HEAD_SHA}" > "$work/changed-all"
    while IFS= read -r path; do
      case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
      after="$(status_at "$HEAD_SHA" "$path")"
"###,
            ),
            (
                r###"    shape_why="the derived directory the base declares in spec-spine.toml is not one the gate reads"
    return 1
  fi
  git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "$parent" "$head" > "$work/shape-paths"
  while IFS= read -r path; do
    case "$path" in
      "$derived"/*) ;;
"###,
                r###"    shape_why="the derived directory the base declares in spec-spine.toml is not one the gate reads"
    return 1
  fi
  git -c core.quotePath=false diff --no-renames --name-only "$parent" "$head" > "$work/shape-paths"
  while IFS= read -r path; do
    case "$path" in
      "$derived"/*) ;;
"###,
            ),
            (
                r###"    shape_why="its head commit's message is not 'statecraft: ${id} implementation complete'"
    return 1
  fi
  git diff --no-renames --ignore-submodules=none --numstat "$parent" "$head" -- "$spec" > "$work/shape-numstat"
  read -r added removed _ < "$work/shape-numstat" || true
  if [ "${added:-} ${removed:-}" = "1 1" ]; then
    git show "$parent:$spec" > "$work/shape-before"
"###,
                r###"    shape_why="its head commit's message is not 'statecraft: ${id} implementation complete'"
    return 1
  fi
  git diff --no-renames --numstat "$parent" "$head" -- "$spec" > "$work/shape-numstat"
  read -r added removed _ < "$work/shape-numstat" || true
  if [ "${added:-} ${removed:-}" = "1 1" ]; then
    git show "$parent:$spec" > "$work/shape-before"
"###,
            ),
            (
                r###"      shape_why="${spec} is not approved and pending or in-progress where the candidate forks from the base"
      return 1 ;;
  esac
  git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "$fork" "$parent" > "$work/shape-delivered"
  while IFS= read -r path; do
    case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
    if [ "$(status_at "$fork" "$path")" != "$(status_at "$parent" "$path")" ] \
"###,
                r###"      shape_why="${spec} is not approved and pending or in-progress where the candidate forks from the base"
      return 1 ;;
  esac
  git -c core.quotePath=false diff --no-renames --name-only "$fork" "$parent" > "$work/shape-delivered"
  while IFS= read -r path; do
    case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
    if [ "$(status_at "$fork" "$path")" != "$(status_at "$parent" "$path")" ] \
"###,
            ),
            (
                r###"  return 0
}

# Revision 50 (spec 169 section 3.3.1): the prefixes the content digest
# excludes, exactly spec 145's derived prefixes as the review reads them at
# <base>: the [layout] derived_dir of spec-spine.toml (.derived when none is
# declared) and the outputDir of the request each `reference check` entry of
# parameters.extraChecks in the policy at <base> names, each admitted by spec
# 145's guard. Nothing is read from the candidate. One prefix per line in
# $work/digest-excludes, and what was not excluded and why in
# $work/digest-notes.
DEFAULT_CONTEXT_PATHS='{{sc:review.default_context_paths}}'
plain_prefix_refusal() {
  local p="$1" seg
  case "$p" in
    "") echo "is empty"; return ;;
    .) echo "is the whole tree"; return ;;
    /*) echo "is absolute"; return ;;
  esac
  if ! LC_ALL=C bash -c '[[ "$1" =~ ^[A-Za-z0-9_./-]+$ ]]' _ "$p"; then
    echo "contains a character outside letters, digits, \`.\`, \`_\`, \`-\` and \`/\`"
    return
  fi
  local IFS=/
  for seg in ${p%/}; do
    case "$seg" in
      "") echo "has an empty segment"; return ;;
      . | ..) echo "has a \`.\` or \`..\` segment"; return ;;
    esac
  done
  case "${p%/}" in */ | *//*) echo "has an empty segment"; return ;; esac
}
# under <a> <b>: 0 when a equals b or lies inside it.
under() {
  case "${1%/}/" in "${2%/}"/*) return 0 ;; esac
  return 1
}
# overlaps <a> <b>: 0 when a equals b, contains it or lies inside it.
overlaps() {
  under "$1" "$2" || under "$2" "$1"
}
# digest_prefix <value> <source> <request>: exclude it, or say why not.
digest_prefix() {
  local value="$1" source="$2" request="$3" why="" p c
  why="$(plain_prefix_refusal "$value")"
  if [ -z "$why" ]; then
    value="${value%/}"
    for p in specs standards .github .claude scripts AGENTS.md REVIEW.md spec-spine.toml "$POLICY" ${request:+"$request"}; do
      if overlaps "$value" "$p"; then why="covers or lies inside the protected path ${p}"; break; fi
    done
  fi
  if [ -z "$why" ] && overlaps "$value" .statecraft; then
    if ! under "$value" .statecraft; then
      why="covers the .statecraft/ area"
    elif [ -z "$digest_derived" ] || ! under "$value" "$digest_derived"; then
      why="lies inside the .statecraft/ area outside its derived directory"
    fi
  fi
  if [ -z "$why" ]; then
    while IFS= read -r c; do
      if overlaps "$value" "$c"; then why="covers or lies inside the governance context document ${c}"; break; fi
    done < "$work/digest-context"
  fi
  if [ -n "$why" ]; then
    printf '%s (%s) %s\n' "$value" "$source" "$why" >> "$work/digest-notes"
    return
  fi
  if ! grep -qxF -- "$value" "$work/digest-excludes"; then
    printf '%s\n' "$value" >> "$work/digest-excludes"
  fi
}
digest_excludes() {
  local at="$1" declared declared_derived=.derived request entry mode oid out_dir source why c policy_at=no
  : > "$work/digest-excludes"
  : > "$work/digest-notes"
  : > "$work/digest-context"
  for c in $DEFAULT_CONTEXT_PATHS; do printf '%s\n' "$c" >> "$work/digest-context"; done
  if git cat-file -e "${at}:${POLICY}" 2> /dev/null && git show "${at}:${POLICY}" > "$work/digest-policy.json" 2> /dev/null \
    && jq -e 'type == "object"' "$work/digest-policy.json" > /dev/null 2>&1; then
    policy_at=yes
    jq -r '(.review.context_paths // []) | if type == "array" then .[] | select(type == "string") else empty end' \
      "$work/digest-policy.json" >> "$work/digest-context" 2> /dev/null || true
  fi
  digest_derived=""
  if git cat-file -e "${at}:spec-spine.toml" 2> /dev/null; then
    declared="$(git show "${at}:spec-spine.toml" 2> /dev/null | awk '
      /^[ \t]*\[/ { t = $0; gsub(/[ \t]/, "", t); sub(/#.*/, "", t); table = t; next }
      !seen && table == "[layout]" && /^[ \t]*derived_dir[ \t]*=[ \t]*"[^"]*"[ \t]*(#.*)?$/ {
        v = $0; sub(/^[^"]*"/, "", v); sub(/".*$/, "", v); print "=" v; seen = 1
      }')"
    if [ -n "$declared" ]; then declared_derived="${declared#=}"; fi
  fi
  if [ -z "$(plain_prefix_refusal "$declared_derived")" ]; then
    digest_derived="${declared_derived%/}"
  fi
  digest_prefix "$declared_derived" "spec-spine.toml derived_dir" ""
  if [ "$policy_at" = yes ]; then
    jq -r '.parameters.extraChecks // [] | if type == "array" then .[] | select(type == "object" and (keys == ["request", "verb"]) and (.verb == "reference check") and (.request | type == "string")) | .request else empty end' \
      "$work/digest-policy.json" 2> /dev/null > "$work/digest-requests" || : > "$work/digest-requests"
    while IFS= read -r request; do
      [ -n "$request" ] || continue
      source="reference export ${request}"
      why="$(plain_prefix_refusal "$request")"
      if [ -n "$why" ]; then
        printf 'the request %s (%s) %s\n' "$request" "$source" "$why" >> "$work/digest-notes"
        continue
      fi
      entry="$(git ls-tree --full-tree "$at" -- "$request" 2> /dev/null | awk -F '\t' -v p="$request" '$2 == p { print $1 }')"
      mode=""
      oid=""
      read -r mode _ oid <<< "$entry" || true
      case "$mode" in
        100644 | 100755) ;;
        *)
          printf 'the request %s (%s) is not a regular file at the base\n' "$request" "$source" >> "$work/digest-notes"
          continue ;;
      esac
      out_dir="$(git cat-file blob "$oid" 2> /dev/null | jq -r 'if type == "object" and (.outputDir | type == "string") then "=" + .outputDir else empty end' 2> /dev/null)" || out_dir=""
      if [ -z "$out_dir" ]; then
        printf 'the request %s (%s) is not JSON with a string outputDir\n' "$request" "$source" >> "$work/digest-notes"
        continue
      fi
      digest_prefix "${out_dir#=}" "$source" "$request"
    done < "$work/digest-requests"
  fi
}

# content_digest <base> <from> <to>: 0, with digest set to the change's
# content digest (spec 169 section 3.3), the SHA-256 of the -U0 diff from
# <from> to <to> without the prefixes excluded at <base>, each file section's
# index lines dropped and hunk headers reduced to @@, the sections sorted
# bytewise and joined; no whitespace is normalised. Otherwise 1.
content_digest() {
  local at="$1" from="$2" to="$3" n i hex p
  local -a pathspec=(-- .)
  digest=""
  digest_excludes "$at"
  while IFS= read -r p; do pathspec+=(":(exclude)${p}"); done < "$work/digest-excludes"
  if ! GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null git -c core.quotePath=true \
    -c diff.noprefix=false -c diff.mnemonicPrefix=false -c diff.relative=false \
    diff --no-ext-diff --no-textconv --no-renames --ignore-submodules=none --binary --full-index \
    --no-color -U0 "$from" "$to" "${pathspec[@]}" > "$work/digest-diff" 2> /dev/null; then
    return 1
  fi
  rm -rf "$work/digest-sections"
  mkdir "$work/digest-sections"
  # One file per section; the diff carries no NUL byte, and every line it
  # writes is LF-terminated, so each is written back with its LF.
  if ! n="$(LC_ALL=C awk -v dir="$work/digest-sections" '
      /^diff --git / { if (out != "") close(out); k++; out = dir "/" k }
      out == "" { next }
      /^index / { next }
      /^@@ / { print "@@" > out; next }
      { print > out }
      END { print k + 0 }' "$work/digest-diff")"; then
    return 1
  fi
  : > "$work/digest-order"
  i=1
  while [ "$i" -le "$n" ]; do
    # Hex keeps the order bytewise: two digits per byte, and a section that
    # is a prefix of another sorts first in both.
    hex="$(od -An -v -tx1 "$work/digest-sections/$i" | tr -d ' \n')"
    printf '%s %s\n' "$hex" "$i" >> "$work/digest-order"
    i=$((i + 1))
  done
  LC_ALL=C sort "$work/digest-order" | while read -r _ i; do cat "$work/digest-sections/$i"; done > "$work/digest-input"
  digest="$(sha256sum < "$work/digest-input" | cut -d' ' -f1)"
  [[ "$digest" =~ ^[0-9a-f]{64}$ ]]
}

# owner_act_v2 <pull request> <base branch> <base> <head>: 0, with
# statement_v2 set to the version 2 statement for the change from the merge
# base of <base> and <head> to <head>, its prefixes read at <base>; otherwise
# 1, and statement_v2 is empty. Every value is the gate's own: REPO, the
# number, the base branch name and the digest it computes.
owner_act_v2() {
  local pr="$1" branch="$2" base="$3" head="$4" from
  statement_v2=""
  v2_why=""
  v2_branch=""
  case "$branch" in
    "" | -* | *[!A-Za-z0-9._/-]*)
      v2_why="the gate cannot read the base branch's name"
      return 1 ;;
  esac
  if ! from="$(git merge-base "$base" "$head" 2> /dev/null)"; then
    v2_why="the head and the base have no merge base"
    return 1
  fi
  if ! content_digest "$base" "$from" "$head"; then
    v2_why="the content digest could not be computed"
    return 1
  fi
  say "owner act v2: content sha256:${digest} over ${from}..${head}"
  if [ -s "$work/digest-notes" ]; then
    say "owner act v2: not excluded from the digest:"
    say "$(sed 's/^/  /' "$work/digest-notes")"
  fi
  v2_branch="$branch"
  statement_v2="$(printf 'statecraft reserved act v2\nrepository: %s\npull-request: %s\nbase: %s\ncontent: sha256:%s\n' "${REPO:-}" "$pr" "$branch" "$digest")"
}

# owner_signed <pull request> <head> [<base branch> <base> [<change head>]]:
# 0 when a
# statecraft-owner-act check run on <head> or a comment of the pull request
# carries an SSH signature, by a key the policy at the base pins, over the
# version 1 statement for that pull request and head or (revision 50, spec
# 169) over the version 2 statement the gate builds for the pull request, the
# base branch and the change to <change head> (<head> when not given); it
# sets signed_by and signed_as. Otherwise 1,
# and signature_why says what is missing. Record and comment text is the
# candidate's side: it is written to files and given to ssh-keygen, and never
# printed. Nothing here writes outside the work directory.
owner_signed() {
  local pr="$1" head="$2" branch="${3:-}" base="${4:-}" change="${5:-$2}" signer count tried i sig statement
  local marked refused="" runs_read=yes
  signed_by=""
  signed_as=""
  signature_why=""
  statement_v2=""
  # One line per pinned entry: a line break inside one is not two keys.
  if ! jq -r '.parameters.ownerSigners // [] | .[] | tostring | gsub("[\r\n]"; "?")' "$work/policy.json" > "$work/signers" 2> /dev/null \
    || [ ! -s "$work/signers" ]; then
"###,
                r###"  return 0
}

# owner_signed <pull request> <head>: 0 when a comment of the pull request
# carries an SSH signature over the statement for that pull request and head
# that verifies against a key the policy at the base pins; it sets
# signed_by. Otherwise 1, and signature_why says what is missing. Comment
# text is the candidate's side: it is written to files and given to
# ssh-keygen, and never printed. Nothing here writes outside the work
# directory.
owner_signed() {
  local pr="$1" head="$2" signer count tried i
  local marked refused=""
  signed_by=""
  signature_why=""
  # One line per pinned entry: a line break inside one is not two keys.
  if ! jq -r '.parameters.ownerSigners // [] | .[] | tostring | gsub("[\r\n]"; "?")' "$work/policy.json" > "$work/signers" 2> /dev/null \
    || [ ! -s "$work/signers" ]; then
"###,
            ),
            (
                r###"    signature_why="ssh-keygen is not on this runner, so no signature can be verified"
    return 1
  fi
  printf 'statecraft reserved act v1\nrepository: %s\npull-request: %s\nhead: %s\n' "${REPO:-}" "$pr" "$head" > "$work/statement"
  # Revision 50: the version 2 statement, when the gate can build it.
  : > "$work/statement-v2"
  if [ -n "$base" ] && owner_act_v2 "$pr" "$branch" "$base" "$change"; then
    printf '%s\n' "$statement_v2" > "$work/statement-v2"
  elif [ -n "$base" ]; then
    say "owner act v2: no version 2 statement: ${v2_why}"
  fi
  # The records first: each statecraft-owner-act check run on the head, the
  # newest first, read only for its output text. Its conclusion, title and
  # source are never read. A head whose runs cannot be read leaves the
  # comments to decide.
  : > "$work/records"
  if gh api "repos/${REPO:-}/commits/${head}/check-runs?check_name=statecraft-owner-act&per_page=100" > "$work/check-runs.json" 2> /dev/null; then
    if ! jq -r '[.check_runs[]? | select(.name == "statecraft-owner-act")] | sort_by(.id) | reverse | .[] | (.output.text // "" | tostring) + "\n"' \
      "$work/check-runs.json" > "$work/records" 2> /dev/null; then
      : > "$work/records"
      runs_read=no
    fi
  else
    runs_read=no
  fi
  if ! gh api --paginate "repos/${REPO:-}/issues/${pr}/comments" --jq '.[].body' > "$work/comments" 2> /dev/null; then
    signature_why="the comments of pull request #${pr} could not be read"
    return 1
  fi
  # Each armored block becomes one file; the awk reads every line. The
  # records' blocks keep their order, newest first; the comments' are
  # numbered oldest first and listed newest first.
  rm -f "$work"/signature.* "$work"/record-signature.*
  local extract='
      { sub(/\r$/, ""); sub(/^[ \t]+/, ""); sub(/[ \t]+$/, "") }
      $0 == "-----BEGIN SSH SIGNATURE-----" { n++; out = dir "/" prefix n; printf "" > out; open = 1 }
      open { print >> out }
      open && $0 == "-----END SSH SIGNATURE-----" { close(out); open = 0 }
      END { print n + 0 }'
  local records
  if ! records="$(awk -v dir="$work" -v prefix=record-signature. "$extract" "$work/records")" \
    || ! count="$(awk -v dir="$work" -v prefix=signature. "$extract" "$work/comments")"; then
    signature_why="the comments and records of pull request #${pr} could not be searched"
    return 1
  fi
  : > "$work/candidates"
  i=1
  while [ "$i" -le "$records" ]; do printf '%s\n' "$work/record-signature.$i" >> "$work/candidates"; i=$((i + 1)); done
  i="$count"
  while [ "$i" -ge 1 ]; do printf '%s\n' "$work/signature.$i" >> "$work/candidates"; i=$((i - 1)); done
  # A bounded number: a signature is posted after the head or change it
  # names, so the newest are read.
  tried=0
  while IFS= read -r sig && [ "$tried" -lt "$SIGNATURES_READ" ]; do
    tried=$((tried + 1))
    for statement in "$work/statement-v2" "$work/statement"; do
      [ -s "$statement" ] || continue
      if ssh-keygen -Y verify -f "$work/allowed-signers" -I owner -n "$SIGN_NAMESPACE" \
        -s "$sig" < "$statement" > "$work/verified" 2> /dev/null; then
        signed_by="$(sed -n 's/.* key \(SHA256:[A-Za-z0-9+\/]*\).*/\1/p' "$work/verified")"
        # Revision 41: ssh-keygen has said whose signature it is, and says
        # nothing of a security key's flags.
        if ! flags_admit "$signed_by" "$sig"; then
          [ -n "$refused" ] || refused="$flags_why"
          signed_by=""
          continue
        fi
        if [ "$statement" = "$work/statement-v2" ]; then signed_as=v2; else signed_as=v1; fi
        return 0
      fi
    done
  done < "$work/candidates"
  local runs="; the head's statecraft-owner-act check runs carry ${records}"
  if [ "$runs_read" = no ]; then runs="; the head's statecraft-owner-act check runs could not be read"; fi
  if [ -n "$refused" ]; then
    signature_why="its comments carry ${count} SSH signature(s) and none is admitted for this head: ${refused}${runs}"
    return 1
  fi
  signature_why="its comments carry ${count} SSH signature(s) and none verifies against a pinned owner key for this head${runs}"
  return 1
}

"###,
                r###"    signature_why="ssh-keygen is not on this runner, so no signature can be verified"
    return 1
  fi
  if ! gh api --paginate "repos/${REPO:-}/issues/${pr}/comments" --jq '.[].body' > "$work/comments" 2> /dev/null; then
    signature_why="the comments of pull request #${pr} could not be read"
    return 1
  fi
  printf 'statecraft reserved act v1\nrepository: %s\npull-request: %s\nhead: %s\n' "${REPO:-}" "$pr" "$head" > "$work/statement"
  # Each armored block becomes one file; the awk reads every line.
  rm -f "$work"/signature.*
  if ! count="$(awk -v dir="$work" '
      { sub(/\r$/, ""); sub(/^[ \t]+/, ""); sub(/[ \t]+$/, "") }
      $0 == "-----BEGIN SSH SIGNATURE-----" { n++; out = dir "/signature." n; printf "" > out; open = 1 }
      open { print >> out }
      open && $0 == "-----END SSH SIGNATURE-----" { close(out); open = 0 }
      END { print n + 0 }' "$work/comments")"; then
    signature_why="the comments of pull request #${pr} could not be searched"
    return 1
  fi
  # The newest first, and a bounded number: a signature is posted after the
  # head it names.
  i="$count"
  tried=0
  while [ "$i" -ge 1 ] && [ "$tried" -lt "$SIGNATURES_READ" ]; do
    if ssh-keygen -Y verify -f "$work/allowed-signers" -I owner -n "$SIGN_NAMESPACE" \
      -s "$work/signature.$i" < "$work/statement" > "$work/verified" 2> /dev/null; then
      signed_by="$(sed -n 's/.* key \(SHA256:[A-Za-z0-9+\/]*\).*/\1/p' "$work/verified")"
      # Revision 41: ssh-keygen has said whose signature it is, and says
      # nothing of a security key's flags.
      if ! flags_admit "$signed_by" "$work/signature.$i"; then
        [ -n "$refused" ] || refused="$flags_why"
        signed_by=""
        i=$((i - 1))
        tried=$((tried + 1))
        continue
      fi
      return 0
    fi
    i=$((i - 1))
    tried=$((tried + 1))
  done
  if [ -n "$refused" ]; then
    signature_why="its comments carry ${count} SSH signature(s) and none is admitted for this head: ${refused}"
    return 1
  fi
  signature_why="its comments carry ${count} SSH signature(s) and none verifies against a pinned owner key for this head"
  return 1
}

"###,
            ),
            (
                r###"signing_help() {
  say "owner signature: the owner signs this head and posts the signature as a comment, before approving the exception or re-running this job:"
  say "  printf 'statecraft reserved act v1\\nrepository: %s\\npull-request: %s\\nhead: %s\\n' '${REPO:-}' '$1' '$2' | ssh-keygen -Y sign -n ${SIGN_NAMESPACE} -f OWNER_PRIVATE_KEY_FILE | gh pr comment $1 --repo '${REPO:-}' --body-file -"
  # Revision 50 (spec 169): or the change, which a rebase that keeps it keeps.
  if [ -n "$statement_v2" ]; then
    say "owner signature: or the owner signs this change (version 2), which survives a rebase that leaves the digest unchanged:"
    say "  printf 'statecraft reserved act v2\\nrepository: %s\\npull-request: %s\\nbase: %s\\ncontent: sha256:%s\\n' '${REPO:-}' '$1' '${v2_branch}' '${digest}' | ssh-keygen -Y sign -n ${SIGN_NAMESPACE} -f OWNER_PRIVATE_KEY_FILE | gh pr comment $1 --repo '${REPO:-}' --body-file -"
  fi
}

blocked=0
"###,
                r###"signing_help() {
  say "owner signature: the owner signs this head and posts the signature as a comment, before approving the exception or re-running this job:"
  say "  printf 'statecraft reserved act v1\\nrepository: %s\\npull-request: %s\\nhead: %s\\n' '${REPO:-}' '$1' '$2' | ssh-keygen -Y sign -n ${SIGN_NAMESPACE} -f OWNER_PRIVATE_KEY_FILE | gh pr comment $1 --repo '${REPO:-}' --body-file -"
}

blocked=0
"###,
            ),
            (
                r###"  say "owner signature: not asked of the adoption; the base carries no policy, so it pins no owner signer"
elif [ "$exception_required" = yes ]; then
  pr_number="$(printf '%s' "${GITHUB_REF:-}" | sed -n 's|^refs/pull/\([0-9][0-9]*\)/merge$|\1|p')"
  if owner_signed "$pr_number" "$HEAD_SHA" "${GITHUB_BASE_REF:-}" "$BASE_SHA"; then
    say "owner signature: verified for #${pr_number} at ${HEAD_SHA} (key ${signed_by}, statement ${signed_as})"
  else
    block "this candidate needs the owner exception, and no owner signature admits #${pr_number:-?} at ${HEAD_SHA}: ${signature_why}"
    if [ -n "$pr_number" ]; then signing_help "$pr_number" "$HEAD_SHA"; fi
  fi
fi
if [ "$trusted" = yes ] && [ "$EVENT_NAME" = merge_group ] && [ "$recorded" = yes ] && [ "$recorded_exception" = success ]; then
  # Revision 50 (spec 169): the version 2 statement names the queued pull
  # request and its base branch, and the digest is the group's own change,
  # from its base to its head; the records are the pull request head's.
  pr_base_ref="$(jq -r '.base.ref // ""' "$work/pr.json" 2> /dev/null || true)"
  if owner_signed "$pr" "$pr_head" "$pr_base_ref" "$BASE_SHA" "$HEAD_SHA"; then
    say "owner signature: verified for #${pr} at ${pr_head} (key ${signed_by}, statement ${signed_as})"
  else
    block "the owner exception recorded for #${pr} is admitted by no owner signature at ${pr_head}: ${signature_why}"
    signing_help "$pr" "$pr_head"
"###,
                r###"  say "owner signature: not asked of the adoption; the base carries no policy, so it pins no owner signer"
elif [ "$exception_required" = yes ]; then
  pr_number="$(printf '%s' "${GITHUB_REF:-}" | sed -n 's|^refs/pull/\([0-9][0-9]*\)/merge$|\1|p')"
  if owner_signed "$pr_number" "$HEAD_SHA"; then
    say "owner signature: verified for #${pr_number} at ${HEAD_SHA} (key ${signed_by})"
  else
    block "this candidate needs the owner exception, and no owner signature admits #${pr_number:-?} at ${HEAD_SHA}: ${signature_why}"
    if [ -n "$pr_number" ]; then signing_help "$pr_number" "$HEAD_SHA"; fi
  fi
fi
if [ "$trusted" = yes ] && [ "$EVENT_NAME" = merge_group ] && [ "$recorded" = yes ] && [ "$recorded_exception" = success ]; then
  if owner_signed "$pr" "$pr_head"; then
    say "owner signature: verified for #${pr} at ${pr_head} (key ${signed_by})"
  else
    block "the owner exception recorded for #${pr} is admitted by no owner signature at ${pr_head}: ${signature_why}"
    signing_help "$pr" "$pr_head"
"###,
            ),
        ],
        CHECKS => vec![
            (
                r###"    printf '%s' "${PR_BODY:-}" > "$body"
    spec_spine couple --base "$BASE_SHA" --head "$HEAD_SHA" --pr-body "$body"
    waived "$BASE_SHA" "$HEAD_SHA"
    # Revision 50: a submodule entry is part of the change whatever .gitmodules says
    # of it, so every diff names --ignore-submodules=none.
    git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "$BASE_SHA...$HEAD_SHA" > "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/statecraft-pr-changed"
    ratified "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/statecraft-pr-changed"
    ;;
  couple-group)
"###,
                r###"    printf '%s' "${PR_BODY:-}" > "$body"
    spec_spine couple --base "$BASE_SHA" --head "$HEAD_SHA" --pr-body "$body"
    waived "$BASE_SHA" "$HEAD_SHA"
    git -c core.quotePath=false diff --no-renames --name-only "$BASE_SHA...$HEAD_SHA" > "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/statecraft-pr-changed"
    ratified "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/statecraft-pr-changed"
    ;;
  couple-group)
"###,
            ),
            (
                r###"    # Each read is its own command, never the left side of a pipe: this shell
    # has no pipefail, and a read that failed into `sort` would be an empty
    # list the waiver rule then trusts (revision 7).
    git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "$BASE_SHA" "$HEAD_SHA" > "$tmp/statecraft-group-paths.raw"
    sort -u "$tmp/statecraft-group-paths.raw" > "$tmp/statecraft-group-paths"
    gh api --paginate "repos/$REPO/pulls/$pr/files" \
      --jq '.[] | .filename, (.previous_filename // empty)' > "$tmp/statecraft-pr-paths.raw"
"###,
                r###"    # Each read is its own command, never the left side of a pipe: this shell
    # has no pipefail, and a read that failed into `sort` would be an empty
    # list the waiver rule then trusts (revision 7).
    git -c core.quotePath=false diff --no-renames --name-only "$BASE_SHA" "$HEAD_SHA" > "$tmp/statecraft-group-paths.raw"
    sort -u "$tmp/statecraft-group-paths.raw" > "$tmp/statecraft-group-paths"
    gh api --paginate "repos/$REPO/pulls/$pr/files" \
      --jq '.[] | .filename, (.previous_filename // empty)' > "$tmp/statecraft-pr-paths.raw"
"###,
            ),
        ],
        GUARD => vec![(
            r###"
# No renames: a renamed path counts as both its old and its new path, so a
# move into or out of a policy path is seen on both sides.
# Revision 50: a submodule entry is part of the change whatever .gitmodules says
# of it, so every diff names --ignore-submodules=none.
changed=$(git -c core.quotePath=true diff --no-renames --ignore-submodules=none --name-only "$merge_base" "$head") \
  || undecided "cannot list the paths changed between $merge_base and $head"

# Revision 27 (spec 071): each Cargo.toml or Cargo.lock is version-only when
"###,
            r###"
# No renames: a renamed path counts as both its old and its new path, so a
# move into or out of a policy path is seen on both sides.
changed=$(git -c core.quotePath=true diff --no-renames --name-only "$merge_base" "$head") \
  || undecided "cannot list the paths changed between $merge_base and $head"

# Revision 27 (spec 071): each Cargo.toml or Cargo.lock is version-only when
"###,
        )],
        WORKFLOW => vec![
            ("{{sc:cell_acts.verifier}}", ""),
            (
                r###"            # Revision 49: a move is a deletion and an addition, and a name outside
            # ASCII is itself. A name git still quotes (a control character, a quote or
            # a backslash) matches no pattern here, so it asks for the owner too.
            git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "${BASE_SHA}...${HEAD_SHA}" | sort -u > "${work}/changed"
            { comm -12 "${work}/set" "${work}/changed"; grep '^scripts/statecraft/' "${work}/changed" || true; grep '^\.github/workflows/' "${work}/changed" || true; grep '^"' "${work}/changed" || true; } | sort -u > "${work}/touched"
            if [ -s "${work}/touched" ]; then
              change=true
"###,
                r###"            # Revision 49: a move is a deletion and an addition, and a name outside
            # ASCII is itself. A name git still quotes (a control character, a quote or
            # a backslash) matches no pattern here, so it asks for the owner too.
            git -c core.quotePath=false diff --no-renames --name-only "${BASE_SHA}...${HEAD_SHA}" | sort -u > "${work}/changed"
            { comm -12 "${work}/set" "${work}/changed"; grep '^scripts/statecraft/' "${work}/changed" || true; grep '^\.github/workflows/' "${work}/changed" || true; grep '^"' "${work}/changed" || true; } | sort -u > "${work}/touched"
            if [ -s "${work}/touched" ]; then
              change=true
"###,
            ),
            (
                r###"              END { exit (bad || !closed || !seen["status"]) ? 1 : 0 }' "${work}/plain-spec.md"
          }
          ratification=false
          git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "${BASE_SHA}...${HEAD_SHA}" > "${work}/changed-all"
          while IFS= read -r path; do
            case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
            if [ "$(status_at "$HEAD_SHA" "$path")" = approved ] && [ "$(status_at "$BASE_SHA" "$path")" != approved ]; then
"###,
                r###"              END { exit (bad || !closed || !seen["status"]) ? 1 : 0 }' "${work}/plain-spec.md"
          }
          ratification=false
          git -c core.quotePath=false diff --no-renames --name-only "${BASE_SHA}...${HEAD_SHA}" > "${work}/changed-all"
          while IFS= read -r path; do
            case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
            if [ "$(status_at "$HEAD_SHA" "$path")" = approved ] && [ "$(status_at "$BASE_SHA" "$path")" != approved ]; then
"###,
            ),
            (
                r###"              shape_why="the derived directory the base declares in spec-spine.toml is not one the gate reads"
              return 1
            fi
            git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "$parent" "$head" > "$work/shape-paths"
            while IFS= read -r path; do
              case "$path" in
                "$derived"/*) ;;
"###,
                r###"              shape_why="the derived directory the base declares in spec-spine.toml is not one the gate reads"
              return 1
            fi
            git -c core.quotePath=false diff --no-renames --name-only "$parent" "$head" > "$work/shape-paths"
            while IFS= read -r path; do
              case "$path" in
                "$derived"/*) ;;
"###,
            ),
            (
                r###"              shape_why="its head commit's message is not 'statecraft: ${id} implementation complete'"
              return 1
            fi
            git diff --no-renames --ignore-submodules=none --numstat "$parent" "$head" -- "$spec" > "$work/shape-numstat"
            read -r added removed _ < "$work/shape-numstat" || true
            if [ "${added:-} ${removed:-}" = "1 1" ]; then
              git show "$parent:$spec" > "$work/shape-before"
"###,
                r###"              shape_why="its head commit's message is not 'statecraft: ${id} implementation complete'"
              return 1
            fi
            git diff --no-renames --numstat "$parent" "$head" -- "$spec" > "$work/shape-numstat"
            read -r added removed _ < "$work/shape-numstat" || true
            if [ "${added:-} ${removed:-}" = "1 1" ]; then
              git show "$parent:$spec" > "$work/shape-before"
"###,
            ),
            (
                r###"                shape_why="${spec} is not approved and pending or in-progress where the candidate forks from the base"
                return 1 ;;
            esac
            git -c core.quotePath=false diff --no-renames --ignore-submodules=none --name-only "$fork" "$parent" > "$work/shape-delivered"
            while IFS= read -r path; do
              case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
              if [ "$(status_at "$fork" "$path")" != "$(status_at "$parent" "$path")" ] \
"###,
                r###"                shape_why="${spec} is not approved and pending or in-progress where the candidate forks from the base"
                return 1 ;;
            esac
            git -c core.quotePath=false diff --no-renames --name-only "$fork" "$parent" > "$work/shape-delivered"
            while IFS= read -r path; do
              case "$path" in spec.md | */spec.md) ;; *) continue ;; esac
              if [ "$(status_at "$fork" "$path")" != "$(status_at "$parent" "$path")" ] \
"###,
            ),
            (
                r###"    runs-on: {{sc:ci.runner}}
    # Read-only: on merge_group the gate reads the recorded review (the
    # entry's pull request, its runs, their jobs and the evidence artifact).
    # Revision 50 (spec 169): checks, for the statecraft-owner-act records on
    # the head.
    permissions:
      contents: read
      actions: read
      pull-requests: read
      checks: read
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
"###,
                r###"    runs-on: {{sc:ci.runner}}
    # Read-only: on merge_group the gate reads the recorded review (the
    # entry's pull request, its runs, their jobs and the evidence artifact).
    permissions:
      contents: read
      actions: read
      pull-requests: read
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
"###,
            ),
        ],
        _ => panic!("revision 50 did not change {path}"),
    }
}

/// Revision 49's body of `path`, from revision 50's `body`.
pub fn before(path: &str, body: &str) -> String {
    let digest = CHANGED
        .iter()
        .find(|(changed, _)| *changed == path)
        .unwrap_or_else(|| panic!("revision 50 did not change {path}"))
        .1;
    let mut text = body.to_string();
    for (new, old) in swaps(path) {
        assert_eq!(text.matches(new).count(), 1, "{path}: {new}");
        text = text.replacen(new, old, 1);
    }
    assert!(!text.contains("evision 50"), "{path}");
    assert_eq!(digest_bytes(text.as_bytes()), digest, "{path}: revision 49");
    text
}
