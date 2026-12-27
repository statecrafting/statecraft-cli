#!/bin/sh
cd "${CLAUDE_PROJECT_DIR:-.}" 2>/dev/null || exit 0
# Spec 002 section 3.14 rule 3: every delivered behavior is gated to a
# Statecraft project and is inert everywhere else. The manifest is the
# gate, not the presence of a specs directory: an unrelated corpus is not
# this product's to report on.
[ -f ".statecraft/environment.json" ] || exit 0
# Spec 002 section 3.23 contract 2, as amended on 2026-09-24 (section 5):
# resolve the binary, then establish that the repository admits it. The same
# resolver is in all four hooks. One variable selects the binary (section 5,
# 2026-09-25): STATECRAFT_SPEC_SPINE. In a managed session (STATECRAFT_RUN_ID
# set) it is the supervisor's resolved path and the only candidate. Outside
# one, a non-empty value is the operator's override and the only candidate,
# and a broken or incompatible one refuses rather than falling back. The
# retired SPEC_SPINE_BIN is reported as ignored and never selects. Otherwise, in
# spec 029's order: the engine spec-spine's launcher resolves, the
# repository-local .bin/spec-spine, the repository's own
# target/release/spec-spine, then PATH; the first one compatible with the
# repository's pin ([meta] required_version) judges; each one passed over is
# named. An unpinned repository takes the first candidate and says it is
# unpinned. Returns 0 with sc set, 1 with sc_why set (not performed), or 2
# when no candidate exists at all.
spec_spine_pin() {
  [ -f "$1/spec-spine.toml" ] || return 0
  awk '
    /^[[:space:]]*\[/ { t=$0; sub(/#.*/, "", t); gsub(/[[:space:]]/, "", t); inmeta = (t == "[meta]"); next }
    inmeta && /^[[:space:]]*required_version[[:space:]]*=/ {
      s=$0; sub(/^[^=]*=[[:space:]]*/, "", s)
      if (substr(s, 1, 1) == "\"") { s=substr(s, 2); i=index(s, "\""); if (i > 0) { print substr(s, 1, i-1); exit } }
    }' "$1/spec-spine.toml" 2>/dev/null
}
spec_spine_version() {
  sv_out=$("$1" --version 2>/dev/null) || return 0
  printf '%s\n' "$sv_out" | head -1 | awk '{print $NF}'
}
# 0 compatible, 1 incompatible, 2 not performed. An exact pin is compared with
# the reported version; any other requirement is put to the binary itself,
# which refuses at configuration load when its version does not satisfy it.
spec_spine_admits() {
  case "$3" in
    =*)
      want=$(printf '%s' "${3#=}" | tr -d '[:space:]')
      if printf '%s' "$want" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'; then
        [ -n "$4" ] || return 2
        [ "$4" = "$want" ] && return 0
        return 1
      fi ;;
  esac
  probe=$("$1" --repo "$2" config show 2>&1); prc=$?
  [ "$prc" = 0 ] && return 0
  # A pin not met is exit 3 below spec-spine 0.26.0 and exit 2 from it, worded
  # the same under both (spec 002 section 5, 2026-09-25, "both exit tables").
  case "$prc" in 2|3) case "$probe" in *'requires spec-spine'*) return 1 ;; esac ;; esac
  return 2
}
# 0 when the repository itself supplies the file at $2: Git tracks it, or a
# directory or link on the way to it, or Git cannot say. A clone brings such a
# file along, so it never runs, not even for its version. An engine a person
# installed there is untracked. Names are compared as a case-insensitive file
# system finds them.
spec_spine_tracked() {
  st_rel=$1
  while :; do
    st_out=$(git -C "$st_root" -c core.fsmonitor=false ls-files -z -- ":(icase,literal)$st_rel" 2>/dev/null | tr '\0' '\n') || return 0
    st_n=$(printf '%s' "$st_rel" | tr -cd / | wc -c)
    st_hit=$(printf '%s\n' "$st_out" | awk -F/ -v n="$st_n" '$0 != "" && NF == n + 1 { hit = 1 } END { print hit + 0 }')
    [ "$st_hit" = 0 ] || return 0
    case "$st_rel" in */*) st_rel=${st_rel%/*} ;; *) return 1 ;; esac
  done
}
spec_spine_supplied() {
  st_root=$(cd "$1" 2>/dev/null && pwd -P) || return 0
  case "$2" in /*) st_at=$2 ;; *) st_at=$PWD/$2 ;; esac
  st_links=0
  while :; do
    st_dir=$(cd "$(dirname "$st_at")" 2>/dev/null && pwd -P) || return 0
    for st_seen in "$st_at" "$st_dir/$(basename "$st_at")"; do
      case "$st_seen" in
        "$1"/*) st_in=${st_seen#"$1"/} ;;
        "$st_root"/*) st_in=${st_seen#"$st_root"/} ;;
        *) continue ;;
      esac
      git -C "$st_root" rev-parse --is-inside-work-tree >/dev/null 2>&1 || return 0
      spec_spine_tracked "$st_in" && return 0
    done
    [ -L "$st_at" ] || return 1
    st_links=$((st_links + 1))
    [ "$st_links" -le 40 ] || return 0
    st_to=$(readlink "$st_at") || return 0
    case "$st_to" in /*) st_at=$st_to ;; *) st_at=$st_dir/$st_to ;; esac
  done
}
spec_spine_resolve() {
  sc=''; sc_rule=''; sc_ver=''; sc_passed=''; sc_why=''; sc_notice=''
  sc_pin=$(spec_spine_pin "$1")
  if [ -n "$sc_pin" ]; then sc_pinned="pin $sc_pin from $1/spec-spine.toml [meta] required_version"; else sc_pinned='unpinned'; fi
  if [ -n "${SPEC_SPINE_BIN:-}" ] && [ -z "${STATECRAFT_SPEC_SPINE:-}" ]; then
    sc_notice="ignored SPEC_SPINE_BIN=$(printf '%s' "$SPEC_SPINE_BIN" | tr '\n\r' '  '): that name is retired and selects nothing; set STATECRAFT_SPEC_SPINE to choose the binary"
  fi
  if [ -n "${STATECRAFT_SPEC_SPINE:-}" ] && [ -n "${STATECRAFT_RUN_ID:-}" ]; then
    if [ -f "$STATECRAFT_SPEC_SPINE" ] && [ -x "$STATECRAFT_SPEC_SPINE" ]; then
      sc=$STATECRAFT_SPEC_SPINE; sc_rule=supervisor; sc_ver=$(spec_spine_version "$sc"); return 0
    fi
    sc_why="the supervisor's binary STATECRAFT_SPEC_SPINE=$STATECRAFT_SPEC_SPINE is not an executable, and no other binary is consulted in a managed session"
    return 1
  fi
  if [ -n "${STATECRAFT_SPEC_SPINE:-}" ]; then
    remedy="Unset STATECRAFT_SPEC_SPINE, or point it at a binary that satisfies the pin; the pin itself moves only as a D-06 change"
    if [ ! -f "$STATECRAFT_SPEC_SPINE" ] || [ ! -x "$STATECRAFT_SPEC_SPINE" ]; then
      sc_why="the override STATECRAFT_SPEC_SPINE=$STATECRAFT_SPEC_SPINE names no executable ($sc_pinned). $remedy"
      return 1
    fi
    v=$(spec_spine_version "$STATECRAFT_SPEC_SPINE")
    if [ -z "$sc_pin" ]; then sc=$STATECRAFT_SPEC_SPINE; sc_rule=override; sc_ver=$v; return 0; fi
    spec_spine_admits "$STATECRAFT_SPEC_SPINE" "$1" "$sc_pin" "$v"
    case $? in
      0) sc=$STATECRAFT_SPEC_SPINE; sc_rule=override; sc_ver=$v; return 0 ;;
      1) sc_why="the override STATECRAFT_SPEC_SPINE=$STATECRAFT_SPEC_SPINE reports ${v:-no version}, which does not satisfy $sc_pinned. $remedy" ;;
      *) sc_why="the override STATECRAFT_SPEC_SPINE=$STATECRAFT_SPEC_SPINE (reports ${v:-no version}) could not be checked against $sc_pinned: its configuration probe failed. $remedy" ;;
    esac
    return 1
  fi
  found=''; sc_launcher=''; sc_lpath=''; sc_path=''
  # A launcher runs the repository's own engine to ask its version, so it is
  # asked from / where the repository supplies one: enough to know a launcher.
  sc_own=''; sc_ask=$1
  for c in "$1/.bin/spec-spine" "$1/target/release/spec-spine"; do
    if [ -f "$c" ] && spec_spine_supplied "$1" "$c"; then sc_own=$c; sc_ask=/; fi
  done
  # Spec 029 section 3.2: the first launcher on PATH is asked for its
  # resolution (frozen: it downloads nothing) and is never itself the judge;
  # the PATH candidate is the first spec-spine on PATH that is not a launcher.
  sc_ifs=$IFS; IFS=:
  for d in $PATH; do
    IFS=$sc_ifs
    c="$d/spec-spine"
    if [ -n "$d" ] && [ -f "$c" ] && [ -x "$c" ]; then
      IFS=$sc_ifs
      if spec_spine_supplied "$1" "$c"; then
        found=1
        sc_passed="${sc_passed}passed over $c (PATH): the repository supplies it, so it is not run
"
        IFS=:
        continue
      fi
      la=$(cd "$sc_ask" && SPEC_SPINE_FROZEN=1 "$c" launcher resolve --json 2>/dev/null)
      if printf '%s' "$la" | grep -q '"verb"[[:space:]]*:[[:space:]]*"launcher'; then
        if [ -z "$sc_launcher" ]; then
          sc_launcher=$c
          if [ -z "$sc_own" ] && printf '%s' "$la" | grep -q '"outcome"[[:space:]]*:[[:space:]]*"ok"'; then
            sc_lpath=$(printf '%s\n' "$la" | sed -n 's/.*"path"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -1)
          fi
          case "$sc_lpath" in
            /*) ;;
            *) sc_lpath=''; found=1
               sc_passed="${sc_passed}passed over the launcher at $c: it resolved no engine
" ;;
          esac
        fi
      elif [ -z "$sc_path" ]; then
        sc_path=$c
      fi
    fi
    IFS=:
  done
  IFS=$sc_ifs
  for pair in "launcher|$sc_lpath" "repository-local install|$1/.bin/spec-spine" \
              "repository build|$1/target/release/spec-spine" "PATH|$sc_path"; do
    rule=${pair%%|*}; c=${pair#*|}
    { [ -n "$c" ] && [ -f "$c" ] && [ -x "$c" ]; } || continue
    found=1
    if spec_spine_supplied "$1" "$c"; then
      sc_passed="${sc_passed}passed over $c ($rule): the repository supplies it, so it is not run
"
      continue
    fi
    v=$(spec_spine_version "$c")
    if [ -z "$sc_pin" ]; then sc=$c; sc_rule=$rule; sc_ver=$v; return 0; fi
    spec_spine_admits "$c" "$1" "$sc_pin" "$v"
    case $? in
      0) sc=$c; sc_rule=$rule; sc_ver=$v; return 0 ;;
      1) sc_passed="${sc_passed}passed over $c ($rule, reports ${v:-no version}): it does not satisfy $sc_pinned
" ;;
      *) sc_why="$c ($rule, reports ${v:-no version}) could not be checked against $sc_pinned: its configuration probe failed, so no later candidate is tried"
         return 1 ;;
    esac
  done
  if [ -n "$found" ]; then
    sc_why="no candidate satisfies $sc_pinned"
    return 1
  fi
  return 2
}
# Spec 202: whether an unresolved claim is refused is the project's setting, the
# one line `FAIL_ON_UNRESOLVED=true|false` of its scripts/statecraft/gate.sh.
# It is read as text at the tip of the remote's default branch, as last
# fetched, because CI takes the gate from the base and never from the
# candidate. The working tree, the index, local commits, the command and the
# environment do not select it. Sets sc_flag (the flag, or empty), sc_from (the
# commit it was read from) and sc_strict (why the default was used, if it was).
spec_spine_git() {
  (unset GIT_DIR GIT_WORK_TREE GIT_COMMON_DIR GIT_INDEX_FILE GIT_NAMESPACE GIT_CONFIG \
     GIT_CONFIG_COUNT GIT_CONFIG_PARAMETERS GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES \
     GIT_REPLACE_REF_BASE GIT_GRAFT_FILE GIT_SHALLOW_FILE
   git -C "$1" --no-replace-objects "$2" "$3" "$4" 2>/dev/null)
}
spec_spine_setting() {
  sc_flag=--fail-on-unresolved; sc_from=''; sc_strict=''; sc_n=0; sc_held=''; sc_many=''
  st_ref=$(spec_spine_git "$1" symbolic-ref --quiet refs/remotes/origin/HEAD)
  case "$st_ref" in refs/remotes/origin/?*) ;; *) st_ref=refs/remotes/origin/main ;; esac
  st_name=${st_ref#refs/remotes/}
  if ! st_at=$(spec_spine_git "$1" rev-parse --verify "$st_ref^{commit}"); then
    sc_strict="the remote's default branch ($st_name) was never fetched here"; return 0
  fi
  sc_from="$(printf '%s' "$st_at" | cut -c1-12) ($st_name)"
  if ! st_gate=$(spec_spine_git "$1" cat-file blob "$st_at:scripts/statecraft/gate.sh"); then
    sc_strict="scripts/statecraft/gate.sh could not be read at $sc_from"; return 0
  fi
  st_lines=$(printf '%s\n' "$st_gate" | grep -F 'FAIL_ON_UNRESOLVED=')
  case "$st_lines" in
    FAIL_ON_UNRESOLVED=true) ;;
    FAIL_ON_UNRESOLVED=false) sc_flag='' ;;
    '') sc_strict="scripts/statecraft/gate.sh at $sc_from has no FAIL_ON_UNRESOLVED line" ;;
    *) sc_strict="scripts/statecraft/gate.sh at $sc_from does not set FAIL_ON_UNRESOLVED once, to true or false" ;;
  esac
  return 0
}
# How many units do not resolve: from the envelope's index half ($1), where the
# engine counts them as errors or as W-001 and W-002, or from the report's own
# words ($2). Sets sc_n (empty where the engine gives no count), sc_many, and
# sc_held where the engine refuses some of them whatever the setting says.
spec_spine_count() {
  sc_n=''; sc_held=''
  case "$2" in *'codebase-index: UNRESOLVED CLAIM'*|*'codebase-index: fresh, but REFUSED'*) sc_held=1 ;; esac
  if [ -n "$1" ]; then
    printf '%s' "$1" | grep -Eq '"errors": *[1-9]' && sc_held=1
    sc_n=$(printf '%s' "$1" | grep -Eo '"(errors|W-001|W-002)": *[0-9]+' | awk -F: '{ n += $2 } END { print n + 0 }')
  else
    sc_n=$(printf '%s\n' "$2" | sed -n -e 's/^codebase-index: fresh, but REFUSED: \([0-9][0-9]*\) .*/\1/p' -e 's/^codebase-index: UNRESOLVED CLAIM: \([0-9][0-9]*\) .*/\1/p' | head -1)
    case "$2" in *'codebase-index: '*) ;; *) sc_n=0 ;; esac
  fi
  if [ -n "$sc_n" ]; then sc_many="$sc_n unresolved claim(s)"; else sc_many='unresolved claims, whose number the engine does not give'; fi
}
# What a refusal over unresolved claims adds where strict was only the default.
spec_spine_default() {
  if [ -n "$sc_strict" ]; then printf ' The setting was not read: %s. Strict is the default.' "$sc_strict"; fi
}
# What a check says where the project's gate reports the claims.
spec_spine_reported() {
  if [ -n "$sc_flag$sc_held" ] || [ "$sc_n" = 0 ]; then return 0; fi
  if [ -n "$sc_n" ]; then st_say=$sc_many; else st_say='any unresolved claim (the engine gives no number here)'; fi
  echo "$1 $st_say: this project's gate reports them and does not refuse them (FAIL_ON_UNRESOLVED=false, read at $sc_from). Run spec-spine index diagnostics for the list"
}
# The judge, for every line that reports a verdict: path, version, rule, pin.
spec_spine_judge() {
  j="judged by $sc (${sc_ver:-no version}, $sc_rule; $sc_pinned"
  if [ -n "${STATECRAFT_RUN_ID:-}" ] && [ "$sc_rule" != supervisor ]; then
    if [ -n "$sc_pin" ]; then j="$j; version-checked, identity not verified"; else j="$j; identity not verified"; fi
  fi
  printf '%s)' "$j"
}
# Spec 029 section 3.4: where the engine's `check --help` lists --json, the
# verdict is read from the envelope's outcome and exit code, never from its
# wording. Sets sc_class (fresh, stale, invalid, unresolved or not-read),
# sc_reg (fresh, stale or invalid), sc_idx (fresh, stale, unresolved or
# stale+unresolved) and sc_detail (the summary's first line, or why nothing
# was established). Returns 1, having run nothing but the help, when the
# engine does not carry --json; only then does the bounded wording reader
# below it answer. The keys are read in spec-spine's sorted order, so the
# index half is everything before the report's "registry" key.
spec_spine_check_json() {
  sc_help=$("$sc" check --help 2>/dev/null)
  case "$sc_help" in *--json*) ;; *) return 1 ;; esac
  case "$sc_help" in *--fail-on-unresolved*) ;; *) return 1 ;; esac
  sc_j=$(cd "$1" && "$sc" check $sc_flag --json 2>/dev/null); sc_jc=$?
  sc_one=$(printf '%s' "$sc_j" | tr -d '\n')
  sc_class=not-read; sc_reg=fresh; sc_idx=fresh
  if ! printf '%s' "$sc_one" | grep -Eq '"tool": *"spec-spine"' || ! printf '%s' "$sc_one" | grep -Eq '"verb": *"check"'; then
    sc_detail="check --json did not answer check's envelope (exit $sc_jc)"; return 0
  fi
  sc_ec=$(printf '%s' "$sc_one" | grep -Eo '"exitCode": *[0-9]+' | head -1 | grep -Eo '[0-9]+$')
  if [ "$sc_ec" != "$sc_jc" ]; then
    sc_detail="check --json declared exit ${sc_ec:-none} and ended $sc_jc"; return 0
  fi
  sc_detail=$(printf '%s' "$sc_one" | grep -Eo '"summary": *"([^"\\]|\\.)*"' | head -1 | sed 's/^"summary": *"//; s/"$//; s/\\n.*//')
  sc_outcome=$(printf '%s' "$sc_one" | grep -Eo '"outcome": *"[a-z]+"' | head -1 | sed 's/.*"\([a-z]*\)"$/\1/')
  sc_ih=${sc_one%%\"registry\":*}
  spec_spine_count "$sc_ih" ''
  case "$sc_outcome" in
    ok) sc_class=fresh; return 0 ;;
    finding) ;;
    *) sc_m=$(printf '%s' "$sc_one" | grep -Eo '"message": *"([^"\\]|\\.)*"' | head -1 | sed 's/^"message": *"//; s/"$//; s/\\n.*//')
       sc_detail="check --json answered ${sc_outcome:-no outcome} (exit $sc_jc): ${sc_m:-$sc_detail}"; return 0 ;;
  esac
  sc_rh=${sc_one#*\"registry\":}; sc_rh=${sc_rh%%\"summary\":*}
  if printf '%s' "$sc_rh" | grep -Eq '"validationPassed": *false'; then sc_reg=invalid
  elif printf '%s' "$sc_rh" | grep -Eq '"fresh": *false'; then sc_reg=stale; fi
  # Spec 202 section 3.4: under the flag, a warning is an unresolved claim too.
  sc_u=0; printf '%s' "$sc_ih" | grep -Eq '"errors": *[1-9]' && sc_u=1
  [ -n "$sc_flag" ] && [ "$sc_n" != 0 ] && sc_u=1
  if printf '%s' "$sc_ih" | grep -Eq '"fresh": *false'; then
    if [ "$sc_u" = 1 ]; then sc_idx=stale+unresolved; else sc_idx=stale; fi
  elif [ "$sc_u" = 1 ]; then sc_idx=unresolved; fi
  if [ "$sc_reg" = invalid ]; then sc_class=invalid
  elif [ "$sc_reg" = stale ] || [ "$sc_idx" = stale ] || [ "$sc_idx" = stale+unresolved ]; then sc_class=stale
  elif [ "$sc_idx" = unresolved ]; then sc_class=unresolved
  else sc_class=invalid; fi
  return 0
}
spec_spine_resolve "${CLAUDE_PROJECT_DIR:-.}"; rrc=$?
[ -n "$sc_notice" ] && printf '%s\n' "$sc_notice" | sed 's/^/[freshness] /'
[ -n "$sc_passed" ] && printf '%s' "$sc_passed" | sed 's/^/[freshness] /'
[ "$rrc" = 2 ] && { echo '[codebase-index] spec-spine absent, staleness check skipped (run /setup)'; exit 0; }
# Advisory (the Stop policy's first part): a binary the repository does not
# admit is reported as a check not performed, never converted into a block.
[ "$rrc" = 0 ] || { echo "[freshness] NOT PERFORMED: $sc_why"; exit 0; }
judge=$(spec_spine_judge)
spec_spine_setting "${CLAUDE_PROJECT_DIR:-.}"
# Every verdict line names its judge (contract 2 rule 6).
say() { echo "$1 $judge"; }
# Read-only by design. A session that has ended cannot commit a regenerated
# index, so writing one here leaves .statecraft/derived/ dirty; an orchestrator that
# refuses to start a session on a dirty tree then never starts one, and the
# pipeline stalls on dirt it produced itself.
#
# Spec 093 3.2, on spec 093's rule: establish the binary understands the verb
# BEFORE reading its exit code. clap spends exit 2 on an unrecognised
# subcommand and this tool spends exit 2 on staleness, so a binary predating
# the check verb (every release before 0.18.0) hands back the staleness code
# without having read either tree.
# Contract 4 as amended (H-4): the flag this hook passes is established too.
if ! "$sc" check --help 2>/dev/null | grep -q -- '--fail-on-unresolved'; then
  ver=$("$sc" --version 2>/dev/null)
  say "[freshness] NOT READ: the binary at $sc does not carry the check verb with --fail-on-unresolved, so neither committed tree was judged. It answers: ${ver:-(nothing)}. The verb needs spec-spine 0.18.0 or later; run /setup."
  exit 0
fi
if spec_spine_check_json "${CLAUDE_PROJECT_DIR:-.}"; then
  spec_spine_reported '[freshness]'
  case "$sc_class" in
    fresh) exit 0 ;;
    stale)
      say '[freshness] STALE: run `spec-spine compile` and `index` and commit the regenerated shards with the change that made them stale.'
      echo '[freshness] Not regenerated here: a write at session end leaves .statecraft/derived/ uncommitted, and the next run refuses a dirty tree.'
      [ "$sc_idx" = stale+unresolved ] && say "[freshness] UNRESOLVED CLAIM as well: $sc_many. Regenerating does not clear it, because the diagnostic is recomputed from the corpus on every run; \`spec-spine index diagnostics\` lists them.$(spec_spine_default)" ;;
    unresolved)
      say "[freshness] UNRESOLVED CLAIM: $sc_many, which this project's gate refuses. That is not staleness and regenerating does not clear it, because the diagnostic is recomputed from the corpus on every run. Fix the spec or the tree; \`spec-spine index diagnostics\` lists them.$(spec_spine_default)" ;;
    invalid)
      say "[freshness] INVALID: the corpus does not validate, which is not staleness and regenerating does not clear it. Run \`spec-spine check\` and fix the violations it names. ($sc_detail)"
      { [ "$sc_idx" != fresh ] || [ "$sc_reg" = stale ]; } && say '[freshness] STALE as well: `spec-spine compile` and `index` clear that part only; commit the regenerated shards with the fix.' ;;
    *)
      ver=$("$sc" --version 2>/dev/null)
      say "[freshness] NOT READ: $sc_detail. The binary at $sc answers: ${ver:-(nothing)}. Regenerating repairs nothing here." ;;
  esac
  exit 0
fi
# Spec 093 3.1: read the verdict, do not guess it. The body this replaced ran
# `check >/dev/null 2>&1` and printed one staleness remedy on every non-zero
# exit. Three of the four codes are not staleness, and regenerating clears
# none of them: exit 1 is a corpus that does not validate, exit 3 is a read
# that was not performed, and since spec 079 exit 2 itself carries an
# unresolved claim whose diagnostic is recomputed from the corpus every run.
out=$("$sc" check $sc_flag 2>&1); c=$?
spec_spine_count '' "$out"
[ "$c" = 0 ] && { spec_spine_reported '[freshness]'; exit 0; }
# spec-spine has two exit tables (spec 002 section 5, 2026-09-25, "both exit
# tables"). From 0.26.0 a stale tree exits 1 and 2 is a refusal to judge, which
# names itself; below it stale is 2 and a refusal 3. The report lines are the
# same under both, so they decide, and a refusal is read before the code.
case "$out" in *'spec-spine: refused:'*|*'spec-spine: config error:'*|*'requires spec-spine'*)
  ver=$("$sc" --version 2>/dev/null)
  say "[freshness] NOT READ: spec-spine refused to judge the tree (check exit $c). The binary at $sc answers: ${ver:-(nothing)}. $(printf '%s\n' "$out" | head -1). Regenerating repairs nothing here."
  exit 0 ;;
esac
case "$c" in
  2)
    named=0
    # The attributed prefixes the verb prints, not the bare word: the composed
    # exit code cannot say which refusal it is holding, and the report can
    # (spec 079 3.3).
    case "$out" in *'spec-registry: STALE'*|*'codebase-index: STALE'*)
      say '[freshness] STALE: run `spec-spine compile` and `index` and commit the regenerated shards with the change that made them stale.'
      echo '[freshness] Not regenerated here: a write at session end leaves .statecraft/derived/ uncommitted, and the next run refuses a dirty tree.'
      named=1 ;;
    esac
    case "$out" in *'codebase-index: UNRESOLVED CLAIM'*|*'codebase-index: fresh, but REFUSED'*)
      say "[freshness] UNRESOLVED CLAIM: $sc_many, which this project's gate refuses. That is not staleness and regenerating does not clear it, because the diagnostic is recomputed from the corpus on every run. Fix the spec or the tree; \`spec-spine index diagnostics\` lists them.$(spec_spine_default)"
      named=1 ;;
    esac
    [ "$named" = 1 ] || say "[freshness] REFUSED: spec-spine check exited 2 with a report this hook does not recognise; it is not reported as fresh, and no remedy is guessed for it."
    ;;
  1)
    # Under --fail-on-unresolved exit 1 carries two readings (contract 4 as
    # amended), and a stale tree can ride along with either; each is named.
    named=0
    case "$out" in *'codebase-index: UNRESOLVED CLAIM'*|*'codebase-index: fresh, but REFUSED'*)
      say "[freshness] UNRESOLVED CLAIM: $sc_many, which this project's gate refuses. That is not staleness and regenerating does not clear it, because the diagnostic is recomputed from the corpus on every run. Fix the spec or the tree; \`spec-spine index diagnostics\` lists them.$(spec_spine_default)"
      named=1 ;;
    esac
    case "$out" in *'spec-registry: INVALID'*|*'spec-registry: REFUSED'*)
      say '[freshness] INVALID: the corpus does not validate, which is not staleness and regenerating does not clear it. Run `spec-spine check` and fix the violations it names.'
      named=1 ;;
    esac
    case "$out" in *'spec-registry: STALE'*|*'codebase-index: STALE'*)
      if [ "$named" = 1 ]; then
        say '[freshness] STALE as well: `spec-spine compile` and `index` clear that part only; commit the regenerated shards with the fix.'
      else
        # spec-spine 0.26.0's table: stale alone is exit 1.
        say '[freshness] STALE: run `spec-spine compile` and `index` and commit the regenerated shards with the change that made them stale.'
        echo '[freshness] Not regenerated here: a write at session end leaves .statecraft/derived/ uncommitted, and the next run refuses a dirty tree.'
        named=1
      fi ;;
    esac
    [ "$named" = 1 ] || say '[freshness] INVALID: the corpus does not validate, which is not staleness and regenerating does not clear it. Run `spec-spine check` and fix the violations it names.' ;;
  3)
    # Spec 093 3.2: the version read qualifies a non-answer, so it is asked
    # here and never on the happy path.
    ver=$("$sc" --version 2>/dev/null)
    say "[freshness] NOT READ: the freshness read was not performed (exit 3: I/O, parse, schema or config). The binary at $sc answers: ${ver:-(nothing)}. Read the error from spec-spine check directly; regenerating repairs nothing here." ;;
  4)
    # spec-spine 0.26.0's table: the read failed (I/O, git, an unreadable
    # shard directory, an internal error).
    ver=$("$sc" --version 2>/dev/null)
    say "[freshness] NOT READ: the freshness read failed (exit 4: I/O, git or internal). The binary at $sc answers: ${ver:-(nothing)}. Read the error from spec-spine check directly; regenerating repairs nothing here." ;;
  *)
    say "[freshness] UNRECOGNISED: spec-spine check exited $c, which this hook does not know how to report; it is not reported as fresh." ;;
esac
true
