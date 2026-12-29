# Spec 172: an act the owner took in the cell may stand where the owner's
# SSH signature is missing. Rendered into this gate only where the project
# declares governance.cell_acts. What such an act must say is computed here
# from the two trees and the review's record, never read from the act; whose
# passkey counts is the policy's at the base. The verifier is the release that
# policy pins, installed by an earlier step of this job only after its build
# provenance verified. Without it no such act is admitted.
ACT_VERIFY="${RUNNER_TEMP:-/nonexistent}/statecraft-act-verify/statecraft-cli"

# sha256_of <file>: its SHA-256.
sha256_of() {
  sha256sum < "$1" | cut -d' ' -f1
}

# tree_of <commit>: its tree as <format>:<oid>, from the checkout, or from the
# API for a queued pull request's head, which a squashed entry does not hold.
tree_of() {
  local oid
  oid="$(git rev-parse -q --verify "$1^{tree}" 2> /dev/null)" \
    || oid="$(gh api "repos/${REPO:-}/git/commits/$1" 2> /dev/null | jq -r '.tree.sha // ""' 2> /dev/null)" || return 1
  case "$oid" in "" | *[!0-9a-f]*) return 1 ;; esac
  case "${#oid}" in 40) echo "sha1:$oid" ;; 64) echo "sha256:$oid" ;; *) return 1 ;; esac
}

# spec_id_of <line of ratified or completed> <word>: the id in a line this
# gate wrote for specs/<id>/spec.md, moved to <word>.
spec_id_of() {
  local id="${1#specs/}"
  id="${id%%/*}"
  case "$id" in "" | *[!A-Za-z0-9._-]*) return 1 ;; esac
  case "$1" in "specs/${id}/spec.md ("*" -> $2)") echo "$id" ;; *) return 1 ;; esac
}

# ratified_shape <id> <fork> <head>: 0 when the change is spec 130's
# ratification of <id> and nothing else: its status line and the one fixed
# entry in its decisions, and otherwise only derived paths. shape_at is then
# the commit that entry names.
ratified_shape() {
  local path="specs/$1/spec.md" derived p n text drop
  shape_why="the change is not the ratification commit of ${path} alone (spec 130 section 3.6)"
  derived="$(derived_dir_at "$2")" || return 1
  while IFS= read -r p; do
    case "$p" in "$path" | "$derived"/*) ;; *) return 1 ;; esac
  done < "$work/changed-all"
  git show "$2:$path" > "$work/shape-base" 2> /dev/null || return 1
  git show "$3:$path" > "$work/shape-head" 2> /dev/null || return 1
  n="$(grep -nE '^\*\*[0-9-]+: ratification\.\*\* This change flips the spec from `draft` to$' "$work/shape-head" | cut -d: -f1)" || return 1
  # More than one such line is more than one number here, and refuses.
  case "$n" in "" | *[!0-9]*) return 1 ;; esac
  sed -n "${n},$((n + 6))p" "$work/shape-head" > "$work/shape-entry"
  text="$(cat "$work/shape-entry")"
  [[ "$text" =~ ^\*\*([0-9]{4}-[0-9]{2}-[0-9]{2}):[^$'\n']*$'\n''`approved` for the text with sha256 `'([0-9a-f]{64})'` at `'([0-9a-f]{40,64})'` (ratification'$'\n''record `'([0-9a-f]{64})'`)' ]] || return 1
  [ "${BASH_REMATCH[2]}" = "$(sha256_of "$work/shape-base")" ] || return 1
  shape_at="${BASH_REMATCH[3]}"
  # shellcheck disable=SC2016
  printf '**%s: ratification.** This change flips the spec from `draft` to\n`approved` for the text with sha256 `%s` at `%s` (ratification\nrecord `%s`). The flip takes effect only through the owner'\''s\napproval of the `review-exception` Environment on this pull request'\''s\nrun, which the gate enforces and which is the ratification of record.\nThis entry records that mechanism; it is not itself evidence of the\napproval.\n' \
    "${BASH_REMATCH[1]}" "${BASH_REMATCH[2]}" "${BASH_REMATCH[3]}" "${BASH_REMATCH[4]}" | cmp -s - "$work/shape-entry" || return 1
  # In the section of decisions.
  text="$(sed -n "1,${n}p" "$work/shape-head" | grep -E '^##? ' | tail -n 1)"
  [[ "$text" =~ ^\#\#\ .*(Resolved\ decisions|Decisions)[[:space:]]*$ ]] || return 1
  # Without the entry and its blank line the head is the base with its status
  # line approved. A heading that followed at once got a blank line too.
  awk 'NR == 1 || !past { if (NR > 1 && $0 == "---") past = 1; else if (/^status:/) $0 = "status: approved" } { print }' "$work/shape-base" > "$work/shape-want"
  for drop in 6 7; do
    awk -v a="$((n - 1))" -v b="$((n + drop))" 'NR < a || NR > b { print } NR == a && $0 != "" { print } NR == b && b == a + 8 && $0 != "" { print }' \
      "$work/shape-head" > "$work/shape-got"
    if cmp -s "$work/shape-want" "$work/shape-got"; then
      shape_why=""
      return 0
    fi
  done
  return 1
}

# findings_bytes <record>: the bytes of its top-level findings member as the
# review job wrote them. The job writes the record with jq, so a record that
# is not jq's own layout is not read.
findings_bytes() {
  jq . "$1" 2> /dev/null | cmp -s - "$1" || return 1
  awk '
    !open && /^  "findings": \[/ { sub(/^  "findings": /, ""); open = 1
      if ($0 !~ /^\[$/) { sub(/,$/, ""); printf "%s", $0; done = 1; exit }
      printf "%s", $0; next }
    open && /^  \],?$/ { printf "\n  ]"; done = 1; exit }
    open { printf "\n%s", $0 }
    END { exit done ? 0 : 1 }' "$1"
}

# cell_reason <words...>: one act this change needs, as the verifier's
# operands, one line each.
cell_reason() {
  local IFS=$'\t'
  printf '%s\n' "$*" >> "$work/cell-reasons"
}

# cell_reasons <pull request> <record head> <base branch> <base> <change head>
# <review result> <evidence file>: write each reason this gate needs the owner
# for as the act that answers it. 1 when one has no act of its own, and
# signature_why says which.
cell_reasons() {
  local pr="$1" head="$2" branch="$3" base="$4" change="$5" result="$6" record="$7" from line id tree
  : > "$work/cell-reasons"
  from="$(git merge-base "$base" "$change" 2> /dev/null)" || { cell_why="the head and the base have no merge base"; return 1; }
  if [ "$waiver" = true ]; then
    cell_why="a waiver has no act in the cell"
    return 1
  fi
  # Revision 53 (spec 206): nor has this, whatever else the change needs.
  if [ "$approved_text" = yes ]; then
    cell_why="a change to an approved spec's text has no act in the cell"
    return 1
  fi
  case "$result" in
    skipped:oversized | skipped:transient)
      cell_why="a review that never read the change has no verdict an act could name"
      return 1 ;;
    skipped:*)
      if [ "$release_candidate" = yes ] || [ "${entry_rc:-no}" = yes ]; then
        cell_why="a release candidate's skipped review has no verdict an act could name"
        return 1
      fi ;;
  esac
  if ! tree="$(tree_of "$head")"; then
    cell_why="the tree of ${head} could not be read"
    return 1
  fi
  if [ "$ratification" = yes ]; then
    if [ "$(wc -l < "$work/ratified")" -ne 1 ] || ! id="$(spec_id_of "$(cat "$work/ratified")" approved)"; then
      cell_why="an act ratifies one specs/<id>/spec.md, and this change ratifies something else or more"
      return 1
    fi
    if ! ratified_shape "$id" "$from" "$change"; then
      cell_why="$shape_why"
      return 1
    fi
    cell_reason ratification --spec "$id" --digest "$(sha256_of "$work/shape-base")"
  fi
  case "$completion" in
    no) ;;
    queued-review)
      if [ "$recorded_result" != no-findings ] || [ "$recorded_gate" != success ]; then line=needed; else line=""; fi ;;
    *) line=needed ;;
  esac
  if [ "$completion" != no ] && [ -n "$line" ]; then
    while IFS= read -r line; do
      if ! id="$(spec_id_of "$line" complete)" || ! git show "${change}:specs/${id}/spec.md" > "$work/completed-spec.md" 2> /dev/null; then
        cell_why="a change of the completion policy, or of a spec outside specs/<id>/spec.md, has no act in the cell"
        return 1
      fi
      cell_reason completion --spec "$id" --digest "$(sha256_of "$work/completed-spec.md")"
    done < "$work/completed"
  fi
  if [ "$authority" = yes ]; then
    cell_reason authority-change --tree "$tree"
  fi
  if [ "$result" = findings ]; then
    if ! jq -e --argjson n "$pr" --arg h "$head" '.result == "findings" and .subject.pullRequest == $n and .subject.head == $h' "$record" > /dev/null 2>&1 \
      || ! findings_bytes "$record" > "$work/cell-findings"; then
      cell_why="the review's record for ${head} could not be read"
      return 1
    fi
    if ! content_digest "$base" "$from" "$change"; then
      cell_why="the content digest could not be computed"
      return 1
    fi
    cell_reason unanswered-findings --tree "$tree" --base "$branch" --content "$digest" \
      --verdict "$(sha256_of "$record")" --findings "$(sha256_of "$work/cell-findings")"
  fi
  if [ ! -s "$work/cell-reasons" ]; then
    cell_why="no reason this change needs the owner for has an act in the cell"
    return 1
  fi
}

# cell_candidates <pull request> <head>: write the file of each armored act
# record on the head's statecraft-owner-act check runs, then in the pull
# request's comments, the newest first, to cell-candidates. A block with no
# end, or that is not base64, is none.
cell_candidates() {
  local n i source
  : > "$work/cell-candidates"
  rm -f "$work"/cell-record.* "$work"/cell-comment.*
  if ! gh api "repos/${REPO:-}/commits/$2/check-runs?check_name=statecraft-owner-act&per_page=100" 2> /dev/null \
    | jq -r '[.check_runs[]? | select(.name == "statecraft-owner-act")] | sort_by(.id) | reverse | .[] | (.output.text // "" | tostring) + "\n"' > "$work/cell-records" 2> /dev/null; then
    : > "$work/cell-records"
  fi
  if ! gh api --paginate "repos/${REPO:-}/issues/$1/comments" --jq '.[].body' > "$work/cell-comments" 2> /dev/null; then
    : > "$work/cell-comments"
  fi
  for source in record comment; do
    n="$(awk -v out="$work/cell-${source}." '
      { gsub(/[ \t\r]/, "") }
      $0 == "-----BEGINSTATECRAFTACTRECORD-----" { text = ""; open = 1; next }
      open && $0 == "-----ENDSTATECRAFTACTRECORD-----" { k++; print text > (out k ".b64"); close(out k ".b64"); open = 0 }
      open { text = text $0 "\n" }
      END { print k + 0 }' "$work/cell-${source}s")"
    i=1
    while [ "$i" -le "$n" ]; do
      if base64 -d < "$work/cell-${source}.$i.b64" > "$work/cell-${source}.$i" 2> /dev/null && [ -s "$work/cell-${source}.$i" ]; then
        printf '%s\n' "$work/cell-${source}.$i"
      fi
      i=$((i + 1))
    done > "$work/cell-list"
    # Records are newest first as read, comments oldest first.
    if [ "$source" = comment ]; then
      awk '{ l[NR] = $0 } END { for (i = NR; i > 0; i--) print l[i] }' "$work/cell-list" >> "$work/cell-candidates"
    else
      cat "$work/cell-list" >> "$work/cell-candidates"
    fi
  done
}

# cell_verified <record> <operands...>: 0 when the pinned verifier admits the
# record for them. It runs with none of this job's environment, so no token
# reaches it. A ratification's commit must also be on the base branch, and the
# one the entry in the spec names.
cell_verified() {
  local file="$1" at
  shift
  if ! env -i PATH="$PATH" HOME="$work" "$ACT_VERIFY" act verify "$file" --json \
    --policy "$work/policy.json" --reason "$@" > "$work/cell-answer" 2> /dev/null; then
    cell_check="$(jq -r '.report.check // "refused"' "$work/cell-answer" 2> /dev/null | grep -Ex '[a-z-]+' || echo refused)"
    return 1
  fi
  # It succeeded, so anything but the admission asked for is no answer to it.
  cell_check=not-the-admission-asked-for
  jq -e --arg r "$1" '.report.outcome == "admitted" and .report.reason == $r' "$work/cell-answer" > /dev/null 2>&1 || return 1
  if [ "$1" = ratification ]; then
    at="$(jq -r '.report.head // ""' "$work/cell-answer")"
    case "$at" in "" | *[!0-9a-f]*) return 1 ;; esac
    cell_check="head-not-on-the-base-branch"
    git merge-base --is-ancestor "$at" "$BASE_SHA" 2> /dev/null || return 1
    cell_check="head-not-the-one-the-entry-names"
    [ "$at" = "$shape_at" ] || return 1
  fi
}

# cell_acts_admit <pull request> <record head> <base branch> <base>
# <change head> <review result> <evidence file>: 0 when every reason this
# change needs the owner for has its own admitted act. Otherwise 1, and
# signature_why says also what is missing here.
cell_acts_admit() {
  local reason file tried check found admitted=""
  local -a operands
  cell_why=""
  case "$1" in "" | *[!0-9]*) return 1 ;; esac
  if [ "$(jq -r '.parameters.cellActs | type' "$work/policy.json" 2> /dev/null)" != object ]; then
    cell_why="the policy at the base pins no cell credentials (governance.cell_acts)"
  elif [ ! -x "$ACT_VERIFY" ]; then
    cell_why="the act verifier the base pins is not installed with its provenance verified"
  elif cell_reasons "$@"; then
    cell_candidates "$1" "$2"
    while IFS= read -r reason; do
      IFS=$'\t' read -r -a operands <<< "$reason"
      tried=0
      found=no
      check="no act record is posted"
      while IFS= read -r file && [ "$tried" -lt "$SIGNATURES_READ" ]; do
        tried=$((tried + 1))
        if cell_verified "$file" "${operands[@]}"; then
          found=yes
          break
        fi
        # The newest record's own answer.
        if [ "$tried" -eq 1 ]; then check="the newest of $(wc -l < "$work/cell-candidates" | tr -d ' ') act record(s) is refused: ${cell_check}"; fi
      done < "$work/cell-candidates"
      if [ "$found" = no ]; then
        cell_why="${cell_why}${cell_why:+; }no act in the cell admits ${operands[0]} (${check})"
      else
        admitted="${admitted}${admitted:+, }${operands[0]} by $(jq -r '.report.act // ""' "$work/cell-answer" | tr -cd '0-9a-f')"
      fi
    done < "$work/cell-reasons"
  fi
  if [ -n "$cell_why" ]; then
    signature_why="${signature_why}; ${cell_why}"
    return 1
  fi
  signed_acts="$admitted"
}

# review_record <head>: this run's own review record for the head.
review_record() {
  rm -rf "$work/own-record"
  mkdir -p "$work/own-record"
  gh run download "${GITHUB_RUN_ID:-}" --repo "${REPO:-}" --name "statecraft-ai-review-$1" --dir "$work/own-record" > /dev/null 2>&1 || true
}

# recorded_unanswered <pull request> <head>: the review result an act must
# answer in the queue. Findings that review notes answer need none (spec 068),
# read again as the review job reads them, by the base's own script.
recorded_unanswered() {
  if [ "$recorded_result" = findings ] \
    && git show "${BASE_SHA}:scripts/statecraft/ai-review.sh" > "$work/ai-review.sh" 2> /dev/null \
    && : > "$work/answered" \
    && PR_NUMBER="$1" HEAD_SHA="$2" EVIDENCE_DIR="$work/record" GITHUB_OUTPUT="$work/answered" RUNNER_TEMP="$work" \
      bash "$work/ai-review.sh" answered > /dev/null 2>&1 \
    && grep -qx 'answered=true' "$work/answered"; then
    echo answered
  else
    echo "$recorded_result"
  fi
}

