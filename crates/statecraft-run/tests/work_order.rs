//! Spec 080 section 3.1 and R-1: the intent records the work order before the
//! attempt's first effect, no later record rewrites it, a retry copies it and
//! only adds to its review list, and a choice outside the rules is refused
//! naming the member.
//!
//! Every test folds a chain re-opened from disk, so what it asserts is what
//! the record holds.

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

use statecraft_environment::time::FixedClock;
use statecraft_run::attempt::Outcome;
use statecraft_run::record::{Chain, Kind};
use statecraft_run::refusal::Accounting;
use statecraft_run::session::{self, INTENT_SUBJECT, IntentDetail};
use statecraft_run::work_order::{
    self, ACCEPTANCE, Choices, DEFAULT_BUDGET_SECONDS, DEFAULT_QUESTION_EXPIRY_SECONDS,
    MAX_BUDGET_SECONDS, MAX_QUESTION_EXPIRY_SECONDS, Mode, NOT_RECORDED, REFUSED, WorkOrder,
};
use std::path::Path;

const RUN: &str = "080-work-order";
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

    /// One attempt under `order`, begun and concluded `failed`, so the next
    /// is a retry.
    fn attempt(&self, order: &WorkOrder, at: i64) -> u32 {
        let mut chain = self.open();
        let session = session::begin_with(
            &mut chain,
            self.target.path(),
            RUN,
            "HEAD",
            &FixedClock(at),
            &IntentDetail {
                work_order: Some(order),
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
        session.attempt
    }
}

#[test]
fn the_defaults_are_the_tables() {
    let order = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    assert_eq!(order.adapter, "claude-code");
    assert_eq!(order.mode, Mode::Worktree);
    assert_eq!(order.budget_seconds, DEFAULT_BUDGET_SECONDS);
    assert_eq!(order.budget_seconds, 900);
    assert_eq!(
        order.question_expiry_seconds,
        DEFAULT_QUESTION_EXPIRY_SECONDS
    );
    assert_eq!(order.question_expiry_seconds, 1800);
    assert_eq!(order.review, vec![ACCEPTANCE.to_string()]);
    assert_eq!(order.operator, NOT_RECORDED);
    assert_eq!(order.host, HOST);
    assert_eq!(order.digest, work_order::digest_of(&order));
    let wire = serde_json::to_value(&order).unwrap();
    for member in [
        "adapter",
        "mode",
        "budgetSeconds",
        "questionExpirySeconds",
        "review",
        "operator",
        "host",
        "digest",
    ] {
        assert!(wire.get(member).is_some(), "{member} in {wire}");
    }
    assert_eq!(wire["mode"], "worktree");
}

#[test]
fn the_intent_records_the_order_before_the_attempts_first_effect() {
    let f = Fixture::new();
    let order = work_order::resolve(
        &Choices {
            mode: Some(Mode::Ask),
            budget_seconds: Some(120),
            question_expiry_seconds: Some(60),
            operator: Some("ada".to_string()),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    {
        let mut chain = f.open();
        session::begin_with(
            &mut chain,
            f.target.path(),
            RUN,
            "HEAD",
            &FixedClock(0),
            &IntentDetail {
                work_order: Some(&order),
                ..IntentDetail::default()
            },
        )
        .unwrap();
    }
    let chain = f.open();
    let entries = chain.entries();
    // The attempt's first record is its intent, and the order is in it:
    // nothing about the attempt precedes the order.
    let first = entries
        .iter()
        .find(|e| e.run_id == RUN && e.attempt == 1)
        .unwrap();
    assert_eq!(first.kind, Kind::Intent);
    assert_eq!(first.subject, INTENT_SUBJECT);
    assert_eq!(
        work_order::from_detail(&first.detail),
        Some(Ok(order.clone()))
    );
    assert_eq!(first.detail["workOrder"]["mode"], "ask");
    assert_eq!(first.detail["workOrder"]["budgetSeconds"], 120);
    assert_eq!(work_order::recorded(&chain, RUN).unwrap(), vec![(1, order)]);
}

#[test]
fn no_later_record_rewrites_the_order() {
    let f = Fixture::new();
    let order = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    f.attempt(&order, 0);
    // A second intent for the same attempt number, as a replay would append,
    // carrying another order: the fold keeps the first.
    {
        let mut chain = f.open();
        let mut other = order.clone();
        other.budget_seconds = 5;
        other.digest = work_order::digest_of(&other);
        chain
            .append(
                "replayed",
                "t9",
                &statecraft_run::Entry {
                    kind: Kind::Intent,
                    run_id: RUN.to_string(),
                    attempt: 1,
                    subject: INTENT_SUBJECT.to_string(),
                    effect_id: statecraft_run::Identity::Absent,
                    idempotency_key: None,
                    detail: serde_json::json!({ "baseCommit": "x", "workOrder": other }),
                },
            )
            .unwrap();
    }
    let chain = f.open();
    assert_eq!(work_order::recorded(&chain, RUN).unwrap(), vec![(1, order)]);
    // The outcome and accounting records carry no order of their own.
    for entry in chain.entries() {
        if entry.kind != Kind::Intent {
            assert!(entry.detail.get("workOrder").is_none(), "{entry:?}");
        }
    }
}

#[test]
fn a_retry_copies_the_order_and_only_adds_to_review() {
    let f = Fixture::new();
    let first = work_order::resolve(
        &Choices {
            budget_seconds: Some(300),
            operator: Some("ada".to_string()),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    f.attempt(&first, 0);

    // No choice given: the retry's order is the run's, from another host too.
    let chain = f.open();
    let retry =
        work_order::for_attempt(&chain, RUN, &Choices::default(), &ratified(), "host-two").unwrap();
    assert_eq!(retry, first);

    // A check given again adds nothing, and the list never shrinks.
    let again = work_order::for_attempt(
        &chain,
        RUN,
        &Choices {
            checks: vec![ACCEPTANCE.to_string()],
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    assert_eq!(again.review, first.review);

    // The same values stated again are not a change.
    let same = work_order::for_attempt(
        &chain,
        RUN,
        &Choices {
            budget_seconds: Some(300),
            operator: Some("ada".to_string()),
            mode: Some(Mode::Worktree),
            adapter: Some("claude-code".to_string()),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    assert_eq!(same, first);
    drop(chain);

    // The retry's own intent holds the copy, and the run's review list is the
    // union of what its attempts record.
    assert_eq!(f.attempt(&retry, 10), 2);
    let chain = f.open();
    let orders = work_order::recorded(&chain, RUN).unwrap();
    assert_eq!(orders, vec![(1, first.clone()), (2, first.clone())]);
    assert_eq!(work_order::review_of(&orders), first.review);
}

// Spec 082 section 3.2: `judges` is covered by the digest, and a retry may
// raise it and never lowers it; a project-declared check is admitted only
// when the caller read it from the declaration.
#[test]
fn a_retry_raises_the_judge_count_and_never_lowers_it() {
    let f = Fixture::new();
    let given = |judges: Option<u8>, checks: &[&str], declared: &[&str]| Choices {
        judges,
        checks: checks.iter().map(|c| (*c).to_string()).collect(),
        declared: declared.iter().map(|c| (*c).to_string()).collect(),
        ..Choices::default()
    };
    let first = work_order::resolve(&given(Some(2), &[], &[]), &ratified(), HOST).unwrap();
    let one = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    assert_eq!((first.judges, one.judges), (2, 1));
    assert_ne!(first.digest, one.digest);
    f.attempt(&first, 0);
    let chain = f.open();
    let retry = |choices| work_order::for_attempt(&chain, RUN, &choices, &ratified(), HOST);
    assert_eq!(retry(given(Some(1), &[], &[])).unwrap().judges, 2);
    assert_eq!(retry(given(Some(3), &[], &[])).unwrap().judges, 3);
    assert_eq!(
        retry(given(Some(4), &[], &[])).unwrap_err().member,
        "judges"
    );
    assert_eq!(
        retry(given(None, &["security"], &[])).unwrap_err().member,
        "review"
    );
    let declared = retry(given(None, &["security", "coverage"], &["security"])).unwrap();
    assert_eq!(declared.review, ["acceptance", "security", "coverage"]);
}

#[test]
fn a_retry_that_names_another_member_is_refused_naming_it() {
    let f = Fixture::new();
    let first = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    f.attempt(&first, 0);
    let chain = f.open();
    let before = chain.entries().len();
    let cases: [(&str, Choices); 5] = [
        (
            "adapter",
            Choices {
                adapter: Some("codex".to_string()),
                ..Choices::default()
            },
        ),
        (
            "mode",
            Choices {
                mode: Some(Mode::Ask),
                ..Choices::default()
            },
        ),
        (
            "budgetSeconds",
            Choices {
                budget_seconds: Some(901),
                ..Choices::default()
            },
        ),
        (
            "questionExpirySeconds",
            Choices {
                question_expiry_seconds: Some(60),
                ..Choices::default()
            },
        ),
        (
            "operator",
            Choices {
                operator: Some("grace".to_string()),
                ..Choices::default()
            },
        ),
    ];
    for (member, choices) in cases {
        let refusal =
            work_order::for_attempt(&chain, RUN, &choices, &ratified(), HOST).expect_err(member);
        assert_eq!(refusal.member, member);
        assert_eq!(refusal.reason(), REFUSED);
        assert_eq!(refusal.reason(), "work-order-refused");
    }
    assert_eq!(chain.entries().len(), before);
}

#[test]
fn a_choice_outside_the_rules_is_refused_naming_the_member() {
    let refused = |choices: Choices| {
        work_order::resolve(&choices, &ratified(), HOST)
            .expect_err("refused")
            .member
    };
    assert_eq!(
        refused(Choices {
            adapter: Some("codex".to_string()),
            ..Choices::default()
        }),
        "adapter"
    );
    for seconds in [0, MAX_BUDGET_SECONDS + 1] {
        assert_eq!(
            refused(Choices {
                budget_seconds: Some(seconds),
                ..Choices::default()
            }),
            "budgetSeconds"
        );
    }
    for seconds in [0, MAX_QUESTION_EXPIRY_SECONDS + 1] {
        assert_eq!(
            refused(Choices {
                question_expiry_seconds: Some(seconds),
                ..Choices::default()
            }),
            "questionExpirySeconds"
        );
    }
    assert_eq!(
        refused(Choices {
            checks: vec!["independent-judge".to_string()],
            ..Choices::default()
        }),
        "review"
    );
    assert_eq!(
        refused(Choices {
            operator: Some("  ".to_string()),
            ..Choices::default()
        }),
        "operator"
    );
    // The maxima themselves are accepted.
    let order = work_order::resolve(
        &Choices {
            budget_seconds: Some(MAX_BUDGET_SECONDS),
            question_expiry_seconds: Some(MAX_QUESTION_EXPIRY_SECONDS),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    assert_eq!(order.budget_seconds, 86_400);
    assert_eq!(order.question_expiry_seconds, 86_400);
}

#[test]
fn a_run_begun_before_the_order_existed_gets_a_fresh_one() {
    let f = Fixture::new();
    {
        let mut chain = f.open();
        let session =
            session::begin(&mut chain, f.target.path(), RUN, "HEAD", &FixedClock(0)).unwrap();
        session::conclude(
            &mut chain,
            f.target.path(),
            &session,
            Outcome::Failed,
            &Accounting::default(),
            serde_json::json!({}),
            &FixedClock(1),
        )
        .unwrap();
    }
    let chain = f.open();
    assert!(work_order::recorded(&chain, RUN).unwrap().is_empty());
    let order = work_order::for_attempt(
        &chain,
        RUN,
        &Choices {
            budget_seconds: Some(60),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    assert_eq!(order.budget_seconds, 60);
}

#[test]
fn an_order_that_does_not_read_is_refused_and_never_guessed() {
    let f = Fixture::new();
    {
        let mut chain = f.open();
        chain
            .append(
                "r/1/intent",
                "t0",
                &statecraft_run::Entry {
                    kind: Kind::Intent,
                    run_id: RUN.to_string(),
                    attempt: 1,
                    subject: INTENT_SUBJECT.to_string(),
                    effect_id: statecraft_run::Identity::Absent,
                    idempotency_key: None,
                    detail: serde_json::json!({ "baseCommit": "x", "workOrder": { "mode": "plan" } }),
                },
            )
            .unwrap();
    }
    let chain = f.open();
    let refusal = work_order::for_attempt(&chain, RUN, &Choices::default(), &ratified(), HOST)
        .expect_err("unreadable");
    assert_eq!(refusal.member, "workOrder");
}

/// Spec 095 section 3.4: an order that sets no limit has the digest it had,
/// and records neither member.
#[test]
fn budget_absent_limits_leave_the_order_and_its_digest_unchanged() {
    let order = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    assert_eq!(order.budget_tokens, None);
    assert_eq!(order.budget_cost_micro_usd, None);
    assert_eq!(order.price_catalog, None);
    let canonical = "{\"adapter\":\"claude-code\",\"budgetSeconds\":900,\"judges\":1,\
                     \"mode\":\"worktree\",\"operator\":\"not-recorded\",\"questionExpirySeconds\":1800,\
                     \"review\":[\"acceptance\"]}";
    assert_eq!(
        order.digest,
        statecraft_environment::digest::digest_bytes(canonical.as_bytes())
    );
    let wire = serde_json::to_value(&order).unwrap();
    for member in ["budgetTokens", "budgetCostMicroUsd", "priceCatalog"] {
        assert!(wire.get(member).is_none(), "{member} in {wire}");
    }
}

/// Spec 095 section 3.4: each limit is recorded, a cost limit beside the
/// catalog identity, and the digest covers all three.
#[test]
fn budget_limits_are_recorded_with_the_catalog_and_covered_by_the_digest() {
    let order = work_order::resolve(
        &Choices {
            budget_tokens: Some(5000),
            budget_cost_micro_usd: Some(work_order::parse_usd("2.5").unwrap()),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    assert_eq!(order.budget_tokens, Some(5000));
    assert_eq!(order.budget_cost_micro_usd, Some(2_500_000));
    assert_eq!(
        order.price_catalog.as_deref(),
        Some(statecraft_run::usage::identity())
    );
    let wire = serde_json::to_value(&order).unwrap();
    assert_eq!(wire["budgetTokens"], 5000);
    assert_eq!(wire["budgetCostMicroUsd"], 2_500_000);
    assert_eq!(wire["priceCatalog"], statecraft_run::usage::identity());
    let plain = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    assert_ne!(order.digest, plain.digest);
    let tokens_only = work_order::resolve(
        &Choices {
            budget_tokens: Some(5000),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    assert_eq!(tokens_only.price_catalog, None);
    assert_ne!(tokens_only.digest, plain.digest);
    assert_ne!(tokens_only.digest, order.digest);
    assert!(order.describe().contains("token limit 5000"));
    assert!(order.describe().contains("cost limit 2.500000 USD"));
    // The order reads back exactly as written.
    let back: WorkOrder = serde_json::from_value(wire).unwrap();
    assert_eq!(back, order);
}

/// Spec 095 section 3.4: the ranges, refused naming the member.
#[test]
fn budget_limits_outside_their_ranges_are_refused_naming_the_member() {
    for (choices, member) in [
        (
            Choices {
                budget_tokens: Some(0),
                ..Choices::default()
            },
            "budgetTokens",
        ),
        (
            Choices {
                budget_tokens: Some(1_000_000_001),
                ..Choices::default()
            },
            "budgetTokens",
        ),
        (
            Choices {
                budget_cost_micro_usd: Some(0),
                ..Choices::default()
            },
            "budgetCost",
        ),
        (
            Choices {
                budget_cost_micro_usd: Some(10_000_000_001),
                ..Choices::default()
            },
            "budgetCost",
        ),
    ] {
        let refused = work_order::resolve(&choices, &ratified(), HOST).unwrap_err();
        assert_eq!(refused.member, member);
        assert_eq!(refused.reason(), REFUSED);
    }
    for (tokens, cost) in [(1, 1), (1_000_000_000, 10_000_000_000)] {
        work_order::resolve(
            &Choices {
                budget_tokens: Some(tokens),
                budget_cost_micro_usd: Some(cost),
                ..Choices::default()
            },
            &ratified(),
            HOST,
        )
        .unwrap();
    }
}

/// Spec 095 section 3.4: `--budget-cost` is US dollars with at most six
/// decimal places.
#[test]
fn budget_cost_is_read_as_dollars_with_at_most_six_places() {
    assert_eq!(work_order::parse_usd("0.000001"), Ok(1));
    assert_eq!(work_order::parse_usd("10000"), Ok(10_000_000_000));
    assert_eq!(work_order::parse_usd("1.5"), Ok(1_500_000));
    assert_eq!(work_order::parse_usd("0.25"), Ok(250_000));
    for bad in [
        "",
        ".",
        "1.",
        ".5",
        "1.0000001",
        "-1",
        "1e3",
        "$1",
        "1,5",
        " 1",
        "99999999999999999999",
    ] {
        assert!(work_order::parse_usd(bad).is_err(), "{bad}");
    }
    assert_eq!(work_order::usd(1_500_000), "1.500000");
}

/// Spec 095 section 3.4: a retry copies the limits; one that states another
/// value, or a limit the run did not set, is refused naming the member.
#[test]
fn budget_a_retry_copies_the_limits_and_refuses_another_value() {
    let f = Fixture::new();
    let first = work_order::resolve(
        &Choices {
            budget_tokens: Some(700),
            budget_cost_micro_usd: Some(3_000_000),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    f.attempt(&first, 0);
    let chain = f.open();
    let retry =
        work_order::for_attempt(&chain, RUN, &Choices::default(), &ratified(), HOST).unwrap();
    assert_eq!(retry, first);
    let same = work_order::for_attempt(
        &chain,
        RUN,
        &Choices {
            budget_tokens: Some(700),
            budget_cost_micro_usd: Some(3_000_000),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    assert_eq!(same, first);
    for (choices, member) in [
        (
            Choices {
                budget_tokens: Some(701),
                ..Choices::default()
            },
            "budgetTokens",
        ),
        (
            Choices {
                budget_cost_micro_usd: Some(1),
                ..Choices::default()
            },
            "budgetCost",
        ),
    ] {
        let refused =
            work_order::for_attempt(&chain, RUN, &choices, &ratified(), HOST).unwrap_err();
        assert_eq!(refused.member, member);
    }
    drop(chain);

    // A run dispatched without a limit gains none on a retry.
    let g = Fixture::new();
    let plain = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    g.attempt(&plain, 0);
    let chain = g.open();
    let refused = work_order::for_attempt(
        &chain,
        RUN,
        &Choices {
            budget_tokens: Some(10),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap_err();
    assert_eq!(refused.member, "budgetTokens");
}

/// Section 5, 2026-12-06: a run whose cost limit was counted with another
/// catalog is not retried under this build's.
#[test]
fn budget_a_cost_limit_under_another_catalog_is_refused_on_retry() {
    let f = Fixture::new();
    let mut first = work_order::resolve(
        &Choices {
            budget_cost_micro_usd: Some(3_000_000),
            ..Choices::default()
        },
        &ratified(),
        HOST,
    )
    .unwrap();
    first.price_catalog = Some("older:0000".to_string());
    first.digest = work_order::digest_of(&first);
    f.attempt(&first, 0);
    let chain = f.open();
    let refused =
        work_order::for_attempt(&chain, RUN, &Choices::default(), &ratified(), HOST).unwrap_err();
    assert_eq!(refused.member, "priceCatalog");
    assert!(refused.detail.contains("older:0000"), "{}", refused.detail);
}

#[test]
fn account_absent_keeps_the_original_digest_and_wire_shape() {
    let order = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    assert!(
        serde_json::to_value(&order)
            .unwrap()
            .get("providerAccount")
            .is_none()
    );
    let original = serde_json::json!({"adapter":"claude-code","budgetSeconds":900,"judges":1,"mode":"worktree","operator":"not-recorded","questionExpirySeconds":1800,"review":["acceptance"]});
    assert_eq!(
        order.digest,
        statecraft_environment::digest::digest_bytes(&serde_json::to_vec(&original).unwrap())
    );
}

#[test]
fn account_pin_is_in_the_digest_and_retry_copies_it() {
    let f = Fixture::new();
    let choices = Choices {
        account: Some("subscription-a".into()),
        ..Choices::default()
    };
    let pinned = work_order::resolve(&choices, &ratified(), HOST).unwrap();
    let unpinned = work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap();
    assert_ne!(pinned.digest, unpinned.digest);
    assert_eq!(
        serde_json::to_value(&pinned).unwrap()["providerAccount"],
        "subscription-a"
    );
    f.attempt(&pinned, 1000);
    let copied =
        work_order::for_attempt(&f.open(), RUN, &Choices::default(), &ratified(), HOST).unwrap();
    assert_eq!(copied, pinned);
    assert!(work_order::for_attempt(&f.open(), RUN, &choices, &ratified(), HOST).is_ok());
    let changed = Choices {
        account: Some("subscription-b".into()),
        ..Choices::default()
    };
    assert_eq!(
        work_order::for_attempt(&f.open(), RUN, &changed, &ratified(), HOST)
            .unwrap_err()
            .member,
        "providerAccount"
    );
}

#[test]
fn account_invalid_labels_are_refused() {
    for label in [
        "",
        "Bad",
        "-leading",
        "has/slash",
        "white space",
        "abcdefghijklmnopqrstuvwxyz0123456",
        "é",
    ] {
        let choices = Choices {
            account: Some(label.into()),
            ..Choices::default()
        };
        assert_eq!(
            work_order::resolve(&choices, &ratified(), HOST)
                .unwrap_err()
                .member,
            "providerAccount",
            "{label}"
        );
    }
}

#[test]
fn account_retry_cannot_add_a_pin() {
    let f = Fixture::new();
    f.attempt(
        &work_order::resolve(&Choices::default(), &ratified(), HOST).unwrap(),
        1000,
    );
    let choices = Choices {
        account: Some("subscription-a".into()),
        ..Choices::default()
    };
    assert_eq!(
        work_order::for_attempt(&f.open(), RUN, &choices, &ratified(), HOST)
            .unwrap_err()
            .member,
        "providerAccount"
    );
}
