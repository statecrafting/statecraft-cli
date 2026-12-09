//! A draft spec in the review fixture's repository, and the producer answers
//! spec 131 asks of spec-spine: `registry list`, `registry plan`,
//! `content select` and `edit-plan`. Shared by `spec_return.rs` and
//! `run_revise.rs`; each declares `json_naming`, `provider_token` and
//! `review_fixture` beside it.

#![allow(dead_code)]

use super::review_fixture::{Fixture, RUN, git};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

/// The spec the fixture's draft is: the review fixture's run id.
pub const SPEC: &str = RUN;

/// What the producer answers beside the review fixture's own answers. Sourced
/// ahead of its `case`, so each branch here ends the script.
const ANSWERS: &str = r#"
case "$*" in
  'registry list --json')
    if [ -f "$here/absent" ]; then echo '{"items":[]}'; exit 0; fi
    echo '{"items":[{"id":"107-x","status":"draft","implementation":"pending"}]}'; exit 0 ;;
  'registry plan --json')
    if [ -f "$here/ready" ]; then echo '{"ready":[{"id":"107-x","status":"draft","title":"a draft"}]}'; else echo '{"ready":[]}'; fi
    exit 0 ;;
  'content select '*)
    if [ -f "$here/content-refusal" ]; then
      echo '{"error":{"kind":"usage","message":"no such selector"},"exitCode":3,"outcome":"usage"}'; exit 3
    fi
    while [ "$#" -gt 0 ]; do case "$1" in --request) req="$2" ;; esac; shift; done
    /bin/cat "$req" > "$here/last-select-request"
    echo x >> "$here/select-calls"
    if /usr/bin/grep -q '"kind":"file"' "$here/last-select-request"; then
      if [ -f "$here/file-item-refusal" ]; then
        echo '{"error":{"kind":"usage","message":"no such file item"},"exitCode":3,"outcome":"usage"}'; exit 3
      fi
      d="$(/bin/cat "$here/file-item-digest")"
    else d="$(/bin/cat "$here/spec-item-digest")"; fi
    printf '{"items":[{"digest":"%s"}]}' "$d"; exit 0 ;;
  'edit-plan '*)
    while [ "$#" -gt 0 ]; do case "$1" in --request) /bin/cp "$2" "$here/last-plan-request" ;; esac; shift; done
    /bin/cat "$here/plan-answer"; exit 0 ;;
esac
"#;

pub const SPEC_ITEM: &str = "sha256:spec-item-digest";
pub const FILE_ITEM: &str = "sha256:file-item-digest";

/// The draft's text, with `extra` appended to its body.
pub fn text(extra: &str) -> String {
    format!(
        "---\nid: \"{SPEC}\"\ntitle: \"A draft\"\nstatus: draft\nimplementation: pending\nobligations:\n  - id: \"R-1\"\n    kind: requirement\n    text: \"it holds\"\n    anchor: \"3-1-the-rule\"\n---\n\n# 107: A draft\n\n## 3. Behavior\n\n### 3.1 The rule\n\nThe rule.{extra}\n"
    )
}

pub fn digest(text: &str) -> String {
    statecraft_environment::digest::digest_bytes(text.as_bytes())
}

pub fn head(t: &Path) -> String {
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(t)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A plan as spec-spine answers one that can be handed to an applier.
pub fn ready_plan(after: &str, effect: &str) -> Value {
    serde_json::json!({
        "status": "ready",
        "authorityEffect": effect,
        "planDigest": "sha256:plan-digest",
        "refusals": [],
        "previews": [{"path": format!("specs/{SPEC}/spec.md"), "afterContent": after}],
    })
}

pub fn refused_plan(reason: &str) -> Value {
    serde_json::json!({
        "exitCode": 1,
        "outcome": "finding",
        "report": {
            "status": "refused",
            "refusals": [{"index": 0, "reason": reason, "detail": format!("{reason}: planned against a, current b")}],
        },
    })
}

impl Fixture {
    /// The producer's spec 131 answers, and the digests it reads.
    pub fn with_draft_answers(&self) {
        std::fs::write(self.bin.path().join("producer.sh"), ANSWERS).unwrap();
        std::fs::write(self.bin.path().join("spec-item-digest"), SPEC_ITEM).unwrap();
        std::fs::write(self.bin.path().join("file-item-digest"), FILE_ITEM).unwrap();
        self.plan(&refused_plan("stale-target"));
    }

    /// What `edit-plan` answers.
    pub fn plan(&self, answer: &Value) {
        std::fs::write(self.bin.path().join("plan-answer"), answer.to_string()).unwrap();
    }

    /// Commit the draft with `extra` in its body, and answer for it.
    pub fn commit_draft(&self, extra: &str) -> String {
        let text = text(extra);
        self.write_and_commit(&text);
        text
    }

    pub fn write_and_commit(&self, text: &str) {
        let t = self.target.path();
        std::fs::create_dir_all(t.join(format!("specs/{SPEC}"))).unwrap();
        std::fs::write(t.join(format!("specs/{SPEC}/spec.md")), text).unwrap();
        git(t, &["add", "."]);
        git(t, &["commit", "--quiet", "-m", "the draft"]);
    }

    /// A commit that leaves the draft alone.
    pub fn commit_elsewhere(&self, name: &str) {
        let t = self.target.path();
        std::fs::write(t.join(name), name).unwrap();
        git(t, &["add", "."]);
        git(t, &["commit", "--quiet", "-m", name]);
    }

    /// `spec return` with the guard and findings given.
    pub fn spec_return(&self, expect: &str, findings: &[&str]) -> (i32, Value) {
        let root = self.root();
        let mut args = vec![
            "spec".to_string(),
            "return".into(),
            root,
            SPEC.into(),
            "alice".into(),
            "not".into(),
            "ready".into(),
            "to".into(),
            "ratify".into(),
            "--expect-digest".into(),
            expect.into(),
        ];
        for f in findings {
            args.push("--finding".into());
            args.push((*f).into());
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.json(&refs)
    }

    /// The return record's lines, or none.
    pub fn return_lines(&self) -> Vec<Value> {
        let dir = self.home.path().join("records");
        let Ok(read) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        read.flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .ends_with(".spec-returns.jsonl")
            })
            .flat_map(|e| {
                std::fs::read_to_string(e.path())
                    .unwrap()
                    .lines()
                    .map(String::from)
                    .collect::<Vec<_>>()
            })
            .map(|l| serde_json::from_str(&l).unwrap())
            .collect()
    }
}
