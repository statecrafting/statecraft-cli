//! The operator's `gh` for a delivered run, scripted (specs 063, 082, 083
//! and 087): the pull-request reads and writes of `land open` and `land
//! record`, the outer gate `land record` reads for an open pull request
//! (the hosted review as spec 062 reads it, with the head's committer date
//! spec 104's start window reads, the head's required checks as
//! `land arm` reads them, and the runs waiting on the review exception),
//! and what `land status`, `land arm` and `land wait` read and write.
//!
//! Every call is appended to `calls` beside the script. Each answer is a
//! file beside it, or a default that reads as nothing; a file may name the
//! head of the run's delivered branch on the local bare `origin.git` (the
//! most recently committed, then the last by name) as `@HEAD@`, so a pull
//! request follows a redelivery without the test knowing the commit. A pull
//! request read as merged moves `origin`'s `main` to that head and leaves
//! `merged` beside the script, as a merge queue that fast-forwards would.
//! Nothing reaches the network.
//!
//! `pr-7.json`, the REST answer, is the one state of pull request 7. The
//! GraphQL reads of spec 063's verbs are dispatched by [`land_graphql`],
//! which `land.rs`'s own scripted `gh` shares; here they answer `node.json`,
//! pull request 7 as GraphQL lists it, with its state and its arming read
//! from `pr-7.json`. `land arm` arms that state; what it reads as next, after
//! an arming, a listing or a body edit, is a file the test leaves beside it.

#![allow(dead_code)]

use serde_json::{Value, json};
use std::path::Path;

/// The GraphQL reads of spec 063's verbs, by the query each sends: a shell
/// `case` over the query that calls `answer <read> [paged]`, which the
/// script including it defines. `land.rs`'s action fixture shares it.
macro_rules! land_graphql {
    () => {
        r#"   query="$4"
   case "$query" in
     *'search(query:'*) answer merged ;;
     *'pullRequests(states:OPEN'*) answer open paged ;;
     *timelineItems*) answer timeline ;;
     *statusCheckRollup*) answer checks paged ;;
     *'signature { isValid }'*) answer signature ;;
     *viewerDefaultMergeMethod*) answer method ;;
     *pullRequest*) answer pr ;;
     *) exit 93 ;;
   esac
"#
    };
}

/// The script. Install it as `gh` on the `PATH` the binary is given.
pub const GH: &str = concat!(
    r#"#!/bin/sh
here="$(dirname "$0")"
printf 'gh %s\n' "$*" >> "$here/calls"
head="$(git --git-dir="$here/origin.git" for-each-ref --count=1 --sort=-committerdate --sort=-refname --format='%(objectname)' refs/heads/statecraft/ 2>/dev/null)"
state=OPEN
armed=null
if /usr/bin/grep -q '"merged":true' "$here/pr-7.json" 2>/dev/null; then state=MERGED
elif /usr/bin/grep -q '"state":"closed"' "$here/pr-7.json" 2>/dev/null; then state=CLOSED; fi
if /usr/bin/grep -q '"auto_merge":{' "$here/pr-7.json" 2>/dev/null; then armed='{"enabledAt":"2026-12-04T00:00:00Z"}'; fi
serve() {
  if [ -f "$here/$1" ]; then /usr/bin/sed -e "s/@HEAD@/$head/g" -e "s/@STATE@/$state/g" -e "s/\"@ARMED@\"/$armed/g" "$here/$1"; else printf '%s\n' "$2"; fi
}
# What pull request 7 reads as after an event, when the test left it.
after() {
  if [ -f "$here/after-$1.json" ]; then /bin/mv "$here/after-$1.json" "$here/pr-7.json"; fi
}
# A test's script, run once when its read is answered.
hook() {
  if [ -f "$here/hook-$1" ]; then /bin/sh "$here/hook-$1" > /dev/null 2>&1; /bin/rm -f "$here/hook-$1"; fi
}
answer() {
  case "$1" in
    pr) printf '{"data":{"repository":{"pullRequest":%s}}}\n' "$(serve node.json '{}')" ;;
    open)
      if [ -f "$here/open.json" ]; then serve open.json
      elif [ "$state" = OPEN ]; then printf '{"data":{"repository":{"pullRequests":{"nodes":[%s],"pageInfo":{"hasNextPage":false}}}}}\n' "$(serve node.json '{}')"
      else echo '{"data":{"repository":{"pullRequests":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}'; fi
      after listed ;;
    merged) serve merged.json '{"data":{"search":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}' ;;
    timeline) serve timeline.json '{"data":{"repository":{"pullRequest":{"timelineItems":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}}' ;;
    checks) serve checks.json '{"data":{"repository":{"object":{"statusCheckRollup":null}}}}' ;;
    signature) serve signature.json '{"data":{"repository":{"object":{"signature":{"isValid":true}}}}}' ;;
    method) serve method.json '{"data":{"repository":{"mergeQueue":null,"viewerDefaultMergeMethod":"SQUASH"}}}' ;;
  esac
  hook "$1"
}
case "$1 $2" in
  'pr merge')
    case "$*" in
      *--disable-auto*) /usr/bin/sed 's/"auto_merge":{[^}]*}/"auto_merge":null/' "$here/pr-7.json" > "$here/pr-7.next" ;;
      *--auto*) /usr/bin/sed 's/"auto_merge":null/"auto_merge":{"merge_method":"squash"}/' "$here/pr-7.json" > "$here/pr-7.next" ;;
      *) exit 94 ;;
    esac
    /bin/mv "$here/pr-7.next" "$here/pr-7.json"
    case "$*" in *--auto*) after armed ;; esac
    exit 0 ;;
  'api graphql')
"#,
    land_graphql!(),
    r#"   exit 0 ;;
  'api -X') ;;
  *) exit 96 ;;
esac
case "$3 $4" in
  'GET repos/o/r/pulls?state=open&head=o:statecraft/107-x'[/.]*) serve open-prs.json '[]' ;;
  # Spec 130: the one branch `land ratify` pushes for a spec.
  'GET repos/o/r/pulls?state=open&head=o:statecraft/ratify/107-x') serve open-prs.json '[]' ;;
  'POST repos/o/r/pulls')
    if [ -f "$here/create-failure" ]; then echo 'gh: HTTP 502' >&2; exit 1; fi
    for a in "$@"; do
      case "$a" in body=*) printf '%s' "${a#body=}" > "$here/body" ;; title=*) printf '%s' "${a#title=}" > "$here/title" ;; base=*) printf '%s' "${a#base=}" > "$here/base" ;; esac
    done
    echo '[{"number":7,"html_url":"https://github.com/o/r/pull/7"}]' > "$here/open-prs.json"
    echo '{"number":7,"html_url":"https://github.com/o/r/pull/7"}' ;;
  'PATCH repos/o/r/pulls/7')
    for a in "$@"; do
      case "$a" in body=*) printf '%s' "${a#body=}" > "$here/body" ;; title=*) exit 92 ;; esac
    done
    after patch
    echo '{"number":7}' ;;
  'GET repos/o/r/pulls/7')
    serve pr-7.json '{}'
    if /usr/bin/grep -q '"merged":true' "$here/pr-7.json" 2>/dev/null && [ -n "$head" ]; then
      : > "$here/merged"
      git --git-dir="$here/origin.git" update-ref refs/heads/main "$head"
    fi ;;
  'GET '*'/files?'*) serve files.json '[]' ;;
  'GET '*check-suites*) serve suites.json '{"check_suites":[]}' ;;
  'GET '*check-runs*) serve review.json '{"check_runs":[]}' ;;
  'GET repos/o/r/commits/'*) serve commit.json '{"commit":{"committer":{"date":"2026-01-01T00:00:00Z"}}}' ;;
  'GET '*statecraft-ci.yml/runs*) serve runs.json '{"workflow_runs":[]}' ;;
  'GET '*/jobs*) echo '{"jobs":[]}' ;;
  'GET '*pending_deployments*) serve pending.json '[]' ;;
  'GET '*'actions/runs?status=waiting'*) serve waiting.json '{"workflow_runs":[]}' ;;
  *) exit 95 ;;
esac
"#
);

/// Install the script as `bin/gh`.
pub fn install(bin: &Path) {
    statecraft_adapter::fixture::install_script(&bin.join("gh"), GH, 0o755).unwrap();
    node(bin, &json!({}));
}

/// Pull request 7 as GraphQL lists it, at the delivered head, on `main`, with
/// `fields` over that. Its state and its arming are `pr-7.json`'s.
pub fn node_value(fields: &Value) -> Value {
    let mut node = json!({"number": 7, "title": "107-x: with obligations",
        "url": "https://github.com/o/r/pull/7", "createdAt": "2026-12-04T09:00:00Z",
        "isDraft": false, "baseRefName": "main", "headRefName": "statecraft/107-x/1",
        "headRefOid": "@HEAD@", "headRepository": {"nameWithOwner": "o/r"},
        "mergeStateStatus": "CLEAN", "state": "@STATE@", "autoMergeRequest": "@ARMED@",
        "mergeQueueEntry": null});
    for (k, v) in fields.as_object().into_iter().flatten() {
        node[k] = v.clone();
    }
    node
}

/// Pull request 7 as GraphQL reads it, with `fields` over the defaults.
pub fn node(bin: &Path, fields: &Value) {
    write(bin, "node.json", &node_value(fields));
}

/// The open pull requests `land status` lists, in place of pull request 7
/// alone.
pub fn listed(bin: &Path, nodes: &[Value]) {
    write(
        bin,
        "open.json",
        &json!({"data": {"repository": {"pullRequests": {"nodes": nodes,
            "pageInfo": {"hasNextPage": false}}}}}),
    );
}

/// What pull request 7 reads as after `land arm` arms it.
pub fn after_arming(bin: &Path, value: &Value) {
    write(bin, "after-armed.json", value);
}

/// What pull request 7 reads as after `land status` next lists it.
pub fn after_listing(bin: &Path, value: &Value) {
    write(bin, "after-listed.json", value);
}

/// Run `script` once, as `sh`, when the read `read` (one of [`land_graphql`]'s
/// words) is next answered.
pub fn on_read(bin: &Path, read: &str, script: &str) {
    std::fs::write(bin.join(format!("hook-{read}")), script).unwrap();
}

fn write(bin: &Path, name: &str, value: &Value) {
    std::fs::write(bin.join(name), value.to_string()).unwrap();
}

/// Pull request 7, open at `head` (`@HEAD@` for the delivered branch's),
/// armed or not.
pub fn open_at(head: &str, armed: bool) -> Value {
    json!({"state": "open", "merged": false,
           "head": {"sha": head, "repo": {"full_name": "o/r"}},
           "auto_merge": if armed { json!({"merge_method": "squash"}) } else { Value::Null }})
}

/// Pull request 7 as the next read answers it.
pub fn pull_request(bin: &Path, value: &Value) {
    write(bin, "pr-7.json", value);
}

/// Pull request 7 open at the delivered branch's head.
pub fn open(bin: &Path, armed: bool) {
    pull_request(bin, &open_at("@HEAD@", armed));
}

/// Pull request 7 merged.
pub fn merged() -> Value {
    json!({"state": "closed", "merged": true, "merge_commit_sha": "abc123"})
}

/// What pull request 7 reads as after its body is next replaced.
pub fn after_body_edit(bin: &Path, value: &Value) {
    write(bin, "after-patch.json", value);
}

/// The hosted review of the delivered head ended with `result`, listing
/// `findings`, in check run 41.
pub fn review(bin: &Path, result: &str, findings: Value) {
    let record = json!({"subject": {"pullRequest": 7, "head": "@HEAD@"},
                        "result": result, "findings": findings});
    write(
        bin,
        "review.json",
        &json!({"check_runs": [{"id": 41, "name": "statecraft-ai-review",
                "html_url": "https://github.com/o/r/runs/41",
                "output": {"text": format!("```json\n{record}\n```")}}]}),
    );
}

/// No review has ended for the delivered head; one is running.
pub fn review_running(bin: &Path) {
    let _ = std::fs::remove_file(bin.join("review.json"));
    write(
        bin,
        "runs.json",
        &json!({"workflow_runs": [{"id": 5, "run_attempt": 1, "head_sha": "@HEAD@",
                "status": "in_progress", "pull_requests": [{"number": 7}]}]}),
    );
}

/// The review that was running has ended.
pub fn review_ended(bin: &Path) {
    let _ = std::fs::remove_file(bin.join("runs.json"));
}

/// The delivered head's committer date as GitHub reports it. Unset, it is
/// long past, so a head with no run reads `absent` (spec 104).
pub fn committed(bin: &Path, date: &str) {
    write(
        bin,
        "commit.json",
        &json!({"commit": {"committer": {"date": date}}}),
    );
}

/// The delivered head committed `seconds` before now, by the system clock.
pub fn committed_seconds_ago(bin: &Path, seconds: i64) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = i64::try_from(now).unwrap() - seconds;
    committed(bin, &statecraft_environment::time::rfc3339_utc(at));
}

/// The delivered head's required checks: each `(name, conclusion)` ended.
pub fn checks(bin: &Path, ended: &[(&str, &str)]) {
    let nodes: Vec<Value> = ended
        .iter()
        .map(|(name, conclusion)| {
            json!({"__typename": "CheckRun", "name": name, "status": "COMPLETED",
                   "conclusion": conclusion, "isRequired": true})
        })
        .collect();
    write(
        bin,
        "checks.json",
        &json!({"data": {"repository": {"object": {"statusCheckRollup": {"contexts": {
            "nodes": nodes, "pageInfo": {"hasNextPage": false}}}}}}}),
    );
}

/// A run for the delivered head waits on the review-exception Environment.
pub fn exception_waiting(bin: &Path) {
    write(
        bin,
        "waiting.json",
        &json!({"workflow_runs": [{"id": 9, "event": "pull_request", "head_sha": "@HEAD@",
                "html_url": "https://github.com/o/r/actions/runs/9",
                "created_at": "2026-12-04T10:00:00Z"}]}),
    );
    write(
        bin,
        "pending.json",
        &json!([{"environment": {"name": "statecraft-review-exception"}}]),
    );
}

/// Every call the script answered, in order.
pub fn calls(bin: &Path) -> String {
    std::fs::read_to_string(bin.join("calls")).unwrap_or_default()
}
