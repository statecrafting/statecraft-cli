//! Whether a candidate stayed in its spec's territory (spec 128).
//!
//! Pure: the caller observes the changed paths and obtains the owners, from
//! `spec-spine scope evaluate` over an export of the base, and this module
//! classes each path and says what the classes do. Ownership is spec-spine's
//! answer and is never computed here. An answer that cannot be read is
//! `unknown`, which refuses and is never `held`.

use crate::authority::{Verdict, names_spec, spec_of_text};
use serde::Deserialize;
use statecraft_run::review::{
    Scope, ScopeChange, ScopeClass, ScopePath, ScopeVerdict, SharedOutputs,
};
use std::collections::{BTreeMap, BTreeSet};

/// The read-document lines whose `scope evaluate` answer this build reads:
/// each carries `ownSpec`, `indexHash` and per entry `path` and `owners`, and
/// `planned` from 0.13. 0.14 (spec-spine 0.35.0) adds another document and
/// leaves this one as it was.
pub const READS_SCOPE_SCHEMAS: [&str; 6] = ["0.8", "0.10", "0.11", "0.12", "0.13", "0.14"];

/// The lines of this document's own version, `documentVersion`, that this
/// build reads. Every spec-spine read document shares `schemaVersion`, so that
/// one moves when an unrelated document is added; an answer that carries its
/// own version is judged by it alone.
pub const READS_SCOPE_DOCUMENTS: [&str; 1] = ["1.0"];

/// One `scope evaluate` answer. The findings are not read (section 3.3): one
/// is raised for a crossing even when the own spec owns the path too.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation {
    schema_version: String,
    /// The own spec, as spec-spine resolved it.
    pub own_spec: String,
    /// The index the owners were read from.
    pub index_hash: String,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Entry {
    path: String,
    owners: Vec<String>,
    #[serde(default)]
    planned: Vec<String>,
}

impl Evaluation {
    /// Read the verb's standard output.
    ///
    /// # Errors
    ///
    /// Why it is no answer: a refusal, in the verb's own words, or a document
    /// or schema this build does not read.
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let value: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|_| "`scope evaluate` answered no JSON document".to_string())?;
        if let Some(message) = value.pointer("/error/message").and_then(|m| m.as_str()) {
            return Err(format!(
                "`scope evaluate` refused: {}",
                message.lines().next().unwrap_or_default()
            ));
        }
        let (what, version, reads): (_, _, &[&str]) = match value.get("documentVersion") {
            Some(own) => (
                "document version",
                own.as_str().map_or_else(|| own.to_string(), str::to_string),
                &READS_SCOPE_DOCUMENTS,
            ),
            None => (
                "schema",
                value["schemaVersion"].as_str().unwrap_or("none").into(),
                &READS_SCOPE_SCHEMAS,
            ),
        };
        let line = version
            .rsplit_once('.')
            .map_or(version.as_str(), |(line, _)| line);
        if !reads.contains(&line) {
            return Err(format!(
                "`scope evaluate` answered {what} {version}, which this build does not read"
            ));
        }
        serde_json::from_value(value).map_err(|error| {
            format!("`scope evaluate` answered a document that is not its own: {error}")
        })
    }

    fn entry(&self, path: &str) -> Result<&Entry, String> {
        self.entries
            .iter()
            .find(|entry| entry.path == path)
            .ok_or_else(|| format!("`scope evaluate` named no owners for {path}"))
    }
}

/// What was observed about one candidate.
#[derive(Debug, Clone, Copy)]
pub struct Observed<'a> {
    /// The base commit.
    pub base: &'a str,
    /// The spec-spine version that answered.
    pub spec_spine: &'a str,
    /// Every changed path, rename detection off.
    pub changes: &'a BTreeMap<String, ScopeChange>,
    /// The base's `generated` patterns, or that it declares none.
    pub shared_outputs: &'a SharedOutputs,
    /// The changed paths those patterns match.
    pub shared: &'a BTreeSet<String>,
}

/// Section 3.4: class every changed path by its owners at the base.
///
/// `at_candidate` is asked only when a path is unclaimed at the base, for the
/// mark of section 3.4, and never chooses a class.
///
/// # Errors
///
/// Why the owners could not be read; the caller records [`unknown`].
pub fn classify(
    observed: Observed<'_>,
    at_base: &Evaluation,
    at_candidate: impl FnOnce() -> Result<Evaluation, String>,
) -> Result<Scope, String> {
    let own = &at_base.own_spec;
    let mut paths = Vec::new();
    for (path, change) in observed.changes {
        let entry = at_base.entry(path)?;
        let text_of = spec_of_text(path);
        let mut owners = entry.owners.clone();
        let class = if owners.contains(own)
            || entry.planned.contains(own)
            || text_of.is_some_and(|directory| names_spec(directory, own))
        {
            ScopeClass::Own
        } else if observed.shared.contains(path) {
            ScopeClass::SharedOutput
        } else if let Some(other) = text_of.filter(|_| *change != ScopeChange::Added) {
            if !owners.iter().any(|owner| owner == other) {
                owners.push(other.to_string());
                owners.sort();
            }
            ScopeClass::OtherSpec
        } else if owners.is_empty() {
            ScopeClass::Unclaimed
        } else {
            ScopeClass::OtherSpec
        };
        paths.push(ScopePath {
            path: path.clone(),
            change: *change,
            class,
            owners,
            claimed_by_candidate: false,
        });
    }
    if paths.iter().any(|p| p.class == ScopeClass::Unclaimed) {
        let candidate = at_candidate().map_err(|e| format!("at the candidate, {e}"))?;
        for path in paths
            .iter_mut()
            .filter(|p| p.class == ScopeClass::Unclaimed)
        {
            path.claimed_by_candidate = candidate.entry(&path.path)?.owners.contains(own);
        }
    }
    let verdict = if paths.iter().any(ScopePath::held) {
        ScopeVerdict::Strayed
    } else {
        ScopeVerdict::Held
    };
    Ok(Scope {
        verdict,
        reason: None,
        base: observed.base.to_string(),
        index_hash: Some(at_base.index_hash.clone()),
        spec_spine: observed.spec_spine.to_string(),
        shared_outputs: Some(observed.shared_outputs.clone()),
        paths,
    })
}

/// The scope of a candidate whose owners could not be read. It names no path,
/// because nothing is known about any.
#[must_use]
pub fn unknown(base: &str, spec_spine: &str, reason: String) -> Scope {
    Scope {
        verdict: ScopeVerdict::Unknown,
        reason: Some(reason),
        base: base.to_string(),
        index_hash: None,
        spec_spine: spec_spine.to_string(),
        shared_outputs: None,
        paths: Vec::new(),
    }
}

/// Section 3.5: a candidate that strayed, or whose scope is unknown, is an
/// authority change, whatever `verdict` concluded. One that held returns
/// `verdict` unchanged.
#[must_use]
pub fn holding(verdict: Verdict, scope: &Scope) -> Verdict {
    let held = match scope.verdict {
        ScopeVerdict::Held => return verdict,
        ScopeVerdict::Strayed => {
            let named: Vec<String> = scope
                .paths
                .iter()
                .filter(|p| p.held())
                .map(|p| match p.owners.as_slice() {
                    [] => format!("{} {}", p.class.word(), p.path),
                    owners => format!("{} {} ({})", p.class.word(), p.path, owners.join(", ")),
                })
                .collect();
            format!(
                "the candidate changes paths outside its spec's territory ({}); a human decision \
                 recorded outside the candidate is required, and the candidate's own suite does \
                 not settle it",
                named.join("; ")
            )
        }
        ScopeVerdict::Unknown => format!(
            "whether the candidate stayed in its spec's territory is unknown: {}, so acceptance \
             is refused on the candidate's own suite; the installed spec-spine is {}",
            scope.reason.as_deref().unwrap_or("no reason was recorded"),
            scope.spec_spine
        ),
    };
    verdict.held_because(&held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authority::{Declared, StaticDeltaReport, evaluate};
    use serde_json::json;

    const OWN: &str = "128-scope-held";

    fn answer(entries: &[(&str, &[&str])]) -> Evaluation {
        let entries: Vec<_> = entries
            .iter()
            .map(|(path, owners)| json!({"path": path, "role": "mutable", "owners": owners}))
            .collect();
        read(
            json!({"schemaVersion": "0.13.0", "ownSpec": OWN, "indexHash": "ix",
            "entries": entries, "findings": []}),
        )
        .unwrap()
    }

    fn read(value: serde_json::Value) -> Result<Evaluation, String> {
        Evaluation::from_json(value.to_string().as_bytes())
    }

    fn classed(
        changes: &[(&str, ScopeChange)],
        shared: &[&str],
        base: &Evaluation,
        candidate: Result<Evaluation, String>,
    ) -> Result<Scope, String> {
        let changes = changes.iter().map(|(p, c)| (p.to_string(), *c)).collect();
        let shared: BTreeSet<String> = shared.iter().map(|p| p.to_string()).collect();
        let patterns = SharedOutputs::Patterns(vec!["gen/**".into()]);
        classify(
            Observed {
                base: "b",
                spec_spine: "0.33.0",
                changes: &changes,
                shared_outputs: &patterns,
                shared: &shared,
            },
            base,
            || candidate,
        )
    }

    fn verdict() -> Verdict {
        let report = StaticDeltaReport {
            members: vec![],
            version: "0.33.0".into(),
        };
        evaluate(&[], &Declared::default(), &report)
    }

    #[test]
    fn scope_the_first_class_that_applies_is_taken() {
        use ScopeChange::{Added, Modified, Removed};
        let base = answer(&[
            ("a.rs", &["063-land-verbs", OWN]),
            ("specs/128-scope-held/spec.md", &[]),
            ("gen/x.json", &["063-land-verbs"]),
            ("b.rs", &["063-land-verbs"]),
            ("specs/063-land-verbs/spec.md", &[]),
            ("specs/999-new/spec.md", &[]),
            ("docs/notes.md", &[]),
            ("new.rs", &[]),
        ]);
        let candidate = answer(&[
            ("specs/999-new/spec.md", &[]),
            ("docs/notes.md", &["063-land-verbs"]),
            ("new.rs", &[OWN]),
        ]);
        let scope = classed(
            &[
                ("a.rs", Modified),
                ("specs/128-scope-held/spec.md", Modified),
                ("gen/x.json", Modified),
                ("b.rs", Removed),
                ("specs/063-land-verbs/spec.md", Modified),
                ("specs/999-new/spec.md", Added),
                ("docs/notes.md", Added),
                ("new.rs", Added),
            ],
            &["gen/x.json"],
            &base,
            Ok(candidate),
        )
        .unwrap();
        assert_eq!(scope.verdict, ScopeVerdict::Strayed);
        let class = |path: &str| {
            let p = scope.paths.iter().find(|p| p.path == path).unwrap();
            (p.class, p.claimed_by_candidate, p.held())
        };
        assert_eq!(class("a.rs"), (ScopeClass::Own, false, false));
        assert_eq!(
            class("specs/128-scope-held/spec.md"),
            (ScopeClass::Own, false, false)
        );
        assert_eq!(
            class("gen/x.json"),
            (ScopeClass::SharedOutput, false, false)
        );
        assert_eq!(class("b.rs"), (ScopeClass::OtherSpec, false, true));
        assert_eq!(
            class("specs/063-land-verbs/spec.md"),
            (ScopeClass::OtherSpec, false, true)
        );
        assert_eq!(
            class("specs/999-new/spec.md"),
            (ScopeClass::Unclaimed, false, true)
        );
        // Another spec's claim in the candidate is no claim of the own spec's.
        assert_eq!(class("docs/notes.md"), (ScopeClass::Unclaimed, false, true));
        assert_eq!(class("new.rs"), (ScopeClass::Unclaimed, true, false));
        let named = scope
            .paths
            .iter()
            .find(|p| p.path == "specs/063-land-verbs/spec.md");
        assert_eq!(named.unwrap().owners, ["063-land-verbs"]);

        let held = holding(verdict(), &scope);
        assert!(held.authority_change && !held.may_accept_on_own_suite);
        assert!(held.note.contains("other-spec b.rs (063-land-verbs)"));
        assert!(held.note.contains("unclaimed docs/notes.md"));
        assert!(!held.note.contains("new.rs"), "{}", held.note);
        assert_eq!(
            scope.line(),
            "strayed: other-spec b.rs (063); unclaimed docs/notes.md; other-spec \
             specs/063-land-verbs/spec.md (063); unclaimed specs/999-new/spec.md"
        );
    }

    #[test]
    fn scope_a_path_the_own_spec_plans_at_the_base_is_own() {
        let base = read(
            json!({"schemaVersion": "0.13.0", "ownSpec": OWN, "indexHash": "ix",
            "entries": [{"path": "new.rs", "owners": [], "planned": [OWN]}]}),
        )
        .unwrap();
        let scope = classed(
            &[("new.rs", ScopeChange::Added)],
            &[],
            &base,
            Err("the candidate is not asked".into()),
        )
        .unwrap();
        assert_eq!(scope.verdict, ScopeVerdict::Held);
        assert_eq!(scope.paths[0].class, ScopeClass::Own);
        assert_eq!(scope.line(), "held (1 own)");
        assert_eq!(holding(verdict(), &scope), verdict());
    }

    /// What spec-spine 0.35.0 answered over this repository, 2026-12-30.
    const ANSWER_0_35: &str = r#"{"entries":[{"owners":["001-boundaries-and-authority","012-remote-desired-state","031-engine-in-bin"],"path":"docs/decisions/00-founding-decisions.md","role":"mutable"},{"owners":[],"path":"notes/none.txt","role":"mutable"},{"owners":[],"path":"specs/128-scope-held/spec.md","role":"mutable"}],"findings":[{"code":"S-002","ownSpec":"128-scope-held","owners":["001-boundaries-and-authority","012-remote-desired-state","031-engine-in-bin"],"path":"docs/decisions/00-founding-decisions.md"},{"code":"S-001","path":"notes/none.txt"},{"code":"S-001","path":"specs/128-scope-held/spec.md"}],"id":"a","indexHash":"7974a615bf0fe1075d0233a4772c8edeb2dd960077c7a2b4c4e1d4e56d3dc4fa","ownSpec":"128-scope-held","schemaVersion":"0.14.0"}"#;

    #[test]
    fn scope_the_recorded_0_35_answer_is_read() {
        let recorded = Evaluation::from_json(ANSWER_0_35.as_bytes()).unwrap();
        assert_eq!(recorded.own_spec, "128-scope-held");
        let owners = |path| recorded.entry(path).unwrap().owners.len();
        assert_eq!(owners("docs/decisions/00-founding-decisions.md"), 3);
        assert_eq!(owners("notes/none.txt"), 0);
    }

    #[test]
    fn scope_an_answer_with_its_own_version_is_judged_by_that_alone() {
        let with = |own: serde_json::Value, shared: &str| {
            let mut value: serde_json::Value = serde_json::from_str(ANSWER_0_35).unwrap();
            value["documentVersion"] = own;
            value["schemaVersion"] = shared.into();
            read(value)
        };
        for shared in ["0.15.0", "0.14.0", "7.0.0"] {
            assert!(with(json!("1.0.0"), shared).is_ok(), "{shared}");
        }
        // A shared version this build reads does not stand in for one it
        // does not.
        for own in [
            json!("1.1.0"),
            json!("2.0.0"),
            json!("0.14.0"),
            json!("1"),
            json!(1.0),
            json!(null),
        ] {
            let refused = with(own.clone(), "0.14.0").unwrap_err();
            assert!(refused.contains("document version"), "{own}: {refused}");
        }
    }

    #[test]
    fn scope_owners_that_cannot_be_read_are_unknown_and_refuse() {
        let stale = json!({"error": {"kind": "stale", "message": "index is stale: x\n  y"},
            "schemaVersion": "1.1.0"});
        assert_eq!(
            read(stale).unwrap_err(),
            "`scope evaluate` refused: index is stale: x"
        );
        for schema in ["0.15.0", "0.1.0", "1.1.0", "13"] {
            let document = json!({"schemaVersion": schema, "ownSpec": OWN, "indexHash": "ix",
                "entries": []});
            assert!(read(document).unwrap_err().contains(schema));
        }
        assert!(Evaluation::from_json(b"usage: spec-spine").is_err());
        assert!(read(json!({"schemaVersion": "0.13.0", "ownSpec": OWN})).is_err());

        // An entry missing at the base, and a candidate that has no answer.
        let missing = classed(
            &[("a.rs", ScopeChange::Added)],
            &[],
            &answer(&[]),
            Ok(answer(&[])),
        );
        assert!(missing.unwrap_err().contains("a.rs"));
        let refused = classed(
            &[("a.rs", ScopeChange::Added)],
            &[],
            &answer(&[("a.rs", &[])]),
            Err("refused".into()),
        );
        assert_eq!(refused.unwrap_err(), "at the candidate, refused");

        let scope = unknown("b", "0.33.0", "the index is stale".into());
        let held = holding(verdict(), &scope);
        assert!(held.authority_change && !held.may_accept_on_own_suite);
        assert!(held.note.contains("the index is stale") && held.note.contains("0.33.0"));
        assert!(scope.paths.is_empty());
        assert_eq!(
            scope.line(),
            "unknown: the index is stale (spec-spine 0.33.0)"
        );
    }
}
