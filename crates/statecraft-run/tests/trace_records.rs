//! Spec 097 sections 3.6 and 3.7 in the records: `sessionMetadata` is a
//! member of the work order, written once, copied by a retry and included in
//! its digest when it holds a pair; `traceContext` sits beside the order in
//! the run's first intent and is in neither the order nor its digest. A run
//! with neither is recorded exactly as before (R-1).

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_environment::time::FixedClock;
use statecraft_run::attempt::Outcome;
use statecraft_run::record::Chain;
use statecraft_run::refusal::Accounting;
use statecraft_run::session::{self, IntentDetail};
use statecraft_run::work_order::{self, Choices, REFUSED, SESSION_METADATA, WorkOrder};
use statecraft_trace::context::{Source, TraceContext};
use std::collections::BTreeMap;
use std::path::Path;

const RUN: &str = "097-trace";
const HOST: &str = "host-one";

fn ratified() -> Vec<String> {
    vec!["claude-code".to_string()]
}

fn git(dir: &Path, args: &[&str]) {
    let out = hermetic_git::command()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

struct Fixture {
    home: tempfile::TempDir,
    target: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let target = tempfile::tempdir().unwrap();
        git(target.path(), &["init", "--quiet"]);
        git(target.path(), &["config", "user.email", "t@example.com"]);
        git(target.path(), &["config", "user.name", "t"]);
        std::fs::write(target.path().join("a.txt"), b"a").unwrap();
        git(target.path(), &["add", "."]);
        git(target.path(), &["commit", "--quiet", "-m", "one"]);
        Self {
            home: tempfile::tempdir().unwrap(),
            target,
        }
    }

    fn open(&self) -> Chain {
        Chain::open(self.home.path(), self.target.path()).unwrap().0
    }

    fn attempt(&self, order: &WorkOrder, context: Option<&TraceContext>, at: i64) {
        let mut chain = self.open();
        let session = session::begin_with(
            &mut chain,
            self.target.path(),
            RUN,
            "HEAD",
            &FixedClock(at),
            &IntentDetail {
                work_order: Some(order),
                trace_context: context,
                ..IntentDetail::default()
            },
        )
        .unwrap();
        session::conclude(
            &mut chain,
            self.target.path(),
            &session,
            Outcome::Failed,
            &Accounting::default(),
            serde_json::json!({}),
            &FixedClock(at + 1),
        )
        .unwrap();
    }
}

fn pairs(given: &[(&str, &str)]) -> BTreeMap<String, String> {
    given
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn with_metadata(given: &[(&str, &str)]) -> Choices {
    Choices {
        session_metadata: pairs(given),
        ..Choices::default()
    }
}

fn context() -> TraceContext {
    TraceContext {
        trace_id: "4bf92f3577b34da6a3ce929d0e0e4736".into(),
        parent_span_id: Some("00f067aa0ba902b7".into()),
        trace_state: Some("k=v".into()),
        source: Source::Caller,
    }
}

/// R-1: an order with no metadata has no member and the digest it had.
#[test]
fn r1_no_metadata_leaves_the_order_and_its_digest_as_they_were() {
    let order = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    let wire = serde_json::to_value(&order).unwrap();
    assert!(wire.get(SESSION_METADATA).is_none(), "{wire}");
    // The seven members' digest, computed as spec 080 wrote it.
    let members: BTreeMap<&str, serde_json::Value> = [
        ("adapter", serde_json::json!(order.adapter)),
        ("budgetSeconds", serde_json::json!(order.budget_seconds)),
        ("judges", serde_json::json!(order.judges)),
        ("mode", serde_json::json!(order.mode)),
        ("operator", serde_json::json!(order.operator)),
        (
            "questionExpirySeconds",
            serde_json::json!(order.question_expiry_seconds),
        ),
        ("review", serde_json::json!(order.review)),
    ]
    .into_iter()
    .collect();
    assert_eq!(
        order.digest,
        statecraft_environment::digest::digest_bytes(&serde_json::to_vec(&members).unwrap())
    );
}

/// R-5: the pairs are the member, and the digest covers them.
#[test]
fn r5_the_pairs_are_the_member_and_in_its_digest() {
    let plain = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    let order =
        work_order::resolve(&with_metadata(&[("team", "infra")]), &ratified(), HOST).unwrap();
    assert_eq!(order.session_metadata, pairs(&[("team", "infra")]));
    assert_eq!(
        serde_json::to_value(&order).unwrap()[SESSION_METADATA],
        serde_json::json!({ "team": "infra" })
    );
    assert_ne!(order.digest, plain.digest);
    let other = work_order::resolve(&with_metadata(&[("team", "web")]), &ratified(), HOST).unwrap();
    assert_ne!(order.digest, other.digest);
    assert!(
        order
            .describe()
            .ends_with(", session metadata [team=infra]")
    );
}

#[test]
fn r5_a_pair_the_flag_would_refuse_is_refused_naming_the_member() {
    let refusal =
        work_order::resolve(&with_metadata(&[("Team", "x")]), &ratified(), HOST).unwrap_err();
    assert_eq!(refusal.member, SESSION_METADATA);
    assert_eq!(refusal.reason(), REFUSED);
    assert_eq!(refusal.reason(), "work-order-refused");
}

/// R-5: a retry copies the pairs; a retry that names other pairs is refused,
/// and one that names the same pairs or none is the same order.
#[test]
fn r5_a_retry_copies_the_pairs_and_refuses_others() {
    let f = Fixture::new();
    let order =
        work_order::resolve(&with_metadata(&[("team", "infra")]), &ratified(), HOST).unwrap();
    f.attempt(&order, None, 0);
    let chain = f.open();
    for same in [Choices::default(), with_metadata(&[("team", "infra")])] {
        let retry = work_order::for_attempt(&chain, RUN, &same, &ratified(), HOST).unwrap();
        assert_eq!(retry, order);
    }
    let refusal = work_order::for_attempt(
        &chain,
        RUN,
        &with_metadata(&[("team", "web")]),
        &ratified(),
        HOST,
    )
    .unwrap_err();
    assert_eq!(refusal.member, SESSION_METADATA);
    assert_eq!(refusal.reason(), REFUSED);
    assert_eq!(refusal.reason(), "work-order-refused");
}

/// R-4 and section 3.6: the context is beside the order in the first intent,
/// read back from the chain, and changes neither the order nor its digest.
#[test]
fn the_trace_context_is_beside_the_order_and_not_in_it() {
    let f = Fixture::new();
    let order = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    f.attempt(&order, Some(&context()), 0);
    let chain = f.open();
    let first = chain
        .entries()
        .into_iter()
        .find(|e| e.run_id == RUN)
        .unwrap();
    assert_eq!(
        first.detail["traceContext"],
        serde_json::json!({
            "traceId": "4bf92f3577b34da6a3ce929d0e0e4736",
            "parentSpanId": "00f067aa0ba902b7",
            "traceState": "k=v",
            "source": "caller",
        })
    );
    assert!(first.detail["workOrder"].get("traceContext").is_none());
    assert_eq!(work_order::from_detail(&first.detail), Some(Ok(order)));
    assert_eq!(session::trace_context(&chain, RUN), Some(context()));
}

/// R-1: with no context in effect the intent has no `traceContext`, and
/// nothing reads one back.
#[test]
fn r1_no_context_writes_no_member() {
    let f = Fixture::new();
    let order = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    f.attempt(&order, None, 0);
    let chain = f.open();
    assert!(
        chain
            .entries()
            .iter()
            .all(|e| e.detail.get("traceContext").is_none())
    );
    assert_eq!(session::trace_context(&chain, RUN), None);
}
