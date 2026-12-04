//! The operator's `gh` for a delivered run, scripted (specs 082, 083 and
//! 087): the pull-request reads and writes of `land open` and `land record`,
//! and the outer gate `land record` reads for an open pull request, which is
//! the hosted review as spec 062 reads it, the head's required checks as
//! `land arm` reads them, and the runs waiting on the review exception.
//!
//! Every call is appended to `calls` beside the script. Each answer is a
//! file beside it, or a default that reads as nothing; a file may name the
//! head of the run's delivered branch on the local bare `origin.git` (the
//! most recently committed, then the last by name) as `@HEAD@`, so a pull request follows a redelivery without the test knowing
//! the commit. A pull request read as merged moves `origin`'s `main` to that
//! head and leaves `merged` beside the script, as a merge queue that
//! fast-forwards would. Nothing reaches the network.
//!
//! `land status` is not scripted here: its reads of every open pull request,
//! the merged history and the producer's plan are spec 063's fixtures'.

#![allow(dead_code)]

use serde_json::{Value, json};
use std::path::Path;

/// The script. Install it as `gh` on the `PATH` the binary is given.
pub const GH: &str = r#"#!/bin/sh
here="$(dirname "$0")"
printf 'gh %s\n' "$*" >> "$here/calls"
head="$(git --git-dir="$here/origin.git" for-each-ref --count=1 --sort=-committerdate --sort=-refname --format='%(objectname)' refs/heads/statecraft/ 2>/dev/null)"
serve() {
  if [ -f "$here/$1" ]; then /usr/bin/sed "s/@HEAD@/$head/g" "$here/$1"; else printf '%s\n' "$2"; fi
}
case "$1 $2" in
  'pr merge')
    case "$*" in *--disable-auto*) ;; *) exit 94 ;; esac
    /usr/bin/sed 's/"auto_merge":{[^}]*}/"auto_merge":null/' "$here/pr-7.json" > "$here/pr-7.next"
    /bin/mv "$here/pr-7.next" "$here/pr-7.json"
    exit 0 ;;
  'api graphql')
    case "$4" in
      *statusCheckRollup*) serve checks.json '{"data":{"repository":{"object":{"statusCheckRollup":null}}}}' ;;
      *) exit 93 ;;
    esac
    exit 0 ;;
  'api -X') ;;
  *) exit 96 ;;
esac
case "$3 $4" in
  'GET repos/o/r/pulls?state=open&head=o:statecraft/107-x/'*) serve open-prs.json '[]' ;;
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
    if [ -f "$here/after-patch.json" ]; then /bin/mv "$here/after-patch.json" "$here/pr-7.json"; fi
    echo '{"number":7}' ;;
  'GET repos/o/r/pulls/7')
    serve pr-7.json '{}'
    if /usr/bin/grep -q '"merged":true' "$here/pr-7.json" 2>/dev/null && [ -n "$head" ]; then
      : > "$here/merged"
      git --git-dir="$here/origin.git" update-ref refs/heads/main "$head"
    fi ;;
  'GET '*check-runs*) serve review.json '{"check_runs":[]}' ;;
  'GET '*statecraft-ci.yml/runs*) serve runs.json '{"workflow_runs":[]}' ;;
  'GET '*/jobs*) echo '{"jobs":[]}' ;;
  'GET '*pending_deployments*) serve pending.json '[]' ;;
  'GET '*'actions/runs?status=waiting'*) serve waiting.json '{"workflow_runs":[]}' ;;
  *) exit 95 ;;
esac
"#;

/// Install the script as `bin/gh`.
pub fn install(bin: &Path) {
    statecraft_adapter::fixture::install_script(&bin.join("gh"), GH, 0o755).unwrap();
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
