//! Spec 164 measures over production-shaped fixture records.
#[path = "support/outcome_report_fixture.rs"]
mod fixture;

use fixture::*;
use serde_json::json;
use statecraft_run::outcome_report::{self as fold, Report, Window};
use statecraft_run::record::Chain;

fn with_chain(test: impl FnOnce(&mut Chain)) {
    let home = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let mut chain = Chain::open(home.path(), target.path()).unwrap().0;
    test(&mut chain);
}

fn report(chain: &Chain) -> Report {
    fold::report(
        &[("repo".into(), fold::facts(chain, &Window::default()))],
        false,
    )
}

#[test]
fn report_landed_metered_cost_and_tokens() {
    with_chain(|c| {
        attempt(c, "landed", 1, Some("api-key"), 1_000_001);
        acceptance(c, "landed", 1, "accepted");
        end(c, "landed", 1, "merged");
        let r = report(c);
        let m = &r.total;
        assert_eq!(m.standings, [("landed".into(), 1)].into());
        let cost = &m.cost_per_landed_change;
        assert_eq!(cost.landed_runs, 1);
        assert_eq!(cost.accounts, ["api-key"]);
        assert_eq!(cost.by_catalog[0].catalog, "v1:digest");
        assert_eq!(cost.by_catalog[0].micro_usd, 1_000_001);
        assert_eq!(cost.by_catalog[0].per_landed_change_micro_usd, 1_000_001);
        assert_eq!(
            (
                cost.tokens.input,
                cost.tokens.output,
                cost.tokens.cache_creation,
                cost.tokens.cache_read,
                cost.tokens.total
            ),
            (10, 20, 30, 40, 100)
        );
        assert_eq!(
            (
                m.acceptance.accepted,
                m.acceptance.judged,
                m.acceptance.rate
            ),
            (1, 1, Some(1.0))
        );
        assert_eq!(r.groups[0].dimensions.repository, "repo");
        assert_eq!(r.groups[0].dimensions.spec, "164-fixture");
        assert_eq!(r.groups[0].dimensions.adapter, "claude-code");
        assert_eq!(r.groups[0].dimensions.provider, "anthropic");
    });
}

#[test]
fn report_held_reworked_then_merged_includes_both_attempts() {
    with_chain(|c| {
        attempt(c, "rework", 1, Some("api-key"), 10);
        acceptance(c, "rework", 1, "accepted");
        hold(c, "rework", 1);
        assert_eq!(report(c).total.standings["held"], 1);
        attempt(c, "rework", 2, Some("api-key"), 20);
        assert_eq!(report(c).total.rework.reworked, 1);
        acceptance(c, "rework", 2, "accepted");
        end(c, "rework", 2, "merged");
        let m = report(c).total;
        assert_eq!(m.standings["landed"], 1);
        assert_eq!(
            (m.rework.reworked, m.rework.landed_or_held, m.rework.rate),
            (1, 1, Some(1.0))
        );
        assert_eq!(m.cost_per_landed_change.by_catalog[0].micro_usd, 30);
        assert_eq!(m.cost_per_landed_change.tokens.attempts, 2);
    });
}

#[test]
fn report_closed_open_undecided_and_not_accepted_tokens() {
    with_chain(|c| {
        for run in ["closed", "open", "undecided", "failed", "waiting"] {
            attempt(c, run, 1, Some("api-key"), 10);
        }
        end(c, "closed", 1, "closed");
        delivery(c, "open", 1, "pull-request", "done", false);
        acceptance(c, "undecided", 1, "accepted");
        acceptance(c, "failed", 1, "failed");
        let m = report(c).total;
        assert_eq!(m.standings["closed"], 1);
        assert_eq!(m.standings["not-accepted"], 2);
        for standing in ["closed", "open", "undecided"] {
            assert_eq!(m.never_landed[standing].total, 100);
        }
        assert_eq!(m.never_landed["not-accepted"].total, 200);
        assert_eq!(
            (
                m.acceptance.accepted,
                m.acceptance.judged,
                m.acceptance.not_accepted_yet
            ),
            (1, 2, 3)
        );
        assert_eq!(m.acceptance.rate, Some(0.5));
        assert_eq!(m.not_recorded["end-not-read"], 1);
        assert!(m.cost_per_landed_change.by_catalog.is_empty());
    });
}

#[test]
fn report_usage_gaps_are_distinct_and_never_estimated() {
    with_chain(|c| {
        for (run, usage, posture) in [
            ("witness", Some(json!("unknown")), "witnessed"),
            ("codex", Some(json!("unknown")), "witness-not-requested"),
            ("old", None, "witness-not-requested"),
            (
                "malformed",
                Some(json!({"models": "bad"})),
                "witness-not-requested",
            ),
        ] {
            intent(c, run, 1, None, false, AT);
            outcome(c, run, 1, usage, posture);
        }
        intent(c, "reconciled", 1, None, false, AT);
        reconciled(c, "reconciled", 1);
        let m = report(c).total;
        for word in [
            "usage-unknown-witnessed",
            "usage-unknown",
            "usage-reconciled",
        ] {
            assert_eq!(m.not_recorded[word], 1);
        }
        assert_eq!(m.not_recorded["usage-not-recorded"], 2);
        assert_eq!(m.not_recorded["credential-type-not-recorded"], 5);
        assert_eq!(m.acceptance.not_accepted_yet, 4);
        assert!(m.never_landed.is_empty());
    });
}

#[test]
fn report_judge_claim_and_outer_results_stay_apart() {
    with_chain(|c| {
        attempt(c, "landed", 1, Some("api-key"), 11);
        acceptance(c, "landed", 1, "accepted");
        verdict(c, "landed", 1);
        delivery(c, "landed", 1, "pull-request", "done", false);
        result(c, "landed", 1);
        delivery(c, "landed", 1, "pull-request", "done", true);
        delivery(c, "landed", 1, "end", "merged", false);
        let r = report(c);
        assert_eq!(r.total.provider_claimed.micro_usd, 250_000);
        assert_eq!(r.total.cost_per_landed_change.by_catalog[0].micro_usd, 11);
        assert_eq!(r.accounts[0].cost.as_ref().unwrap()["v1:digest"], 11);
        assert_eq!(r.total.not_recorded["judge-usage-not-recorded"], 1);
        assert_eq!(r.total.not_recorded["outer-review-usage-not-recorded"], 1);
        assert_eq!(r.total.rework.delivery_results["passed"], 1);
        assert_eq!(
            (r.total.rework.redeliveries, r.total.rework.runs_redelivered),
            (1, 1)
        );
    });
}

#[test]
fn report_subscription_and_unrecorded_accounts_have_tokens_only() {
    with_chain(|c| {
        for (run, kind) in [
            ("key", Some("api-key")),
            ("subscription", Some("subscription")),
            ("unknown", None),
        ] {
            attempt(c, run, 1, kind, 99);
            end(c, run, 1, "merged");
        }
        let r = report(c);
        assert_eq!(r.total.cost_per_landed_change.by_catalog[0].micro_usd, 99);
        assert_eq!(r.total.cost_per_landed_change.by_catalog[0].landed_runs, 1);
        assert_eq!(
            r.total.cost_per_landed_change.attempts_left_out["subscription"],
            1
        );
        assert_eq!(
            r.total.cost_per_landed_change.attempts_left_out["credential-type-not-recorded"],
            1
        );
        for label in ["subscription", "not-recorded"] {
            let line = r.accounts.iter().find(|a| a.account == label).unwrap();
            assert_eq!((line.attempts, line.tokens.total), (1, 100));
            assert!(line.cost.is_none());
            assert!(serde_json::to_value(line).unwrap().get("cost").is_none());
        }
        assert_eq!(
            r.accounts
                .iter()
                .find(|a| a.account == "subscription")
                .unwrap()
                .headroom
                .as_deref(),
            Some("not-recorded")
        );
    });
}

#[test]
fn report_catalogs_are_separate_and_incomplete_sums_are_lower_bounds() {
    with_chain(|c| {
        for (run, catalog, micro, incomplete) in [
            ("one", "v1:a", 3, 1),
            ("two", "v2:b", 7, 0),
            ("three", "v1:a", 2, 0),
        ] {
            intent(c, run, 1, Some("api-key"), false, AT);
            let mut u = usage(catalog, micro);
            u["incompleteRequests"] = json!(incomplete);
            outcome(c, run, 1, Some(u), "witness-not-requested");
            end(c, run, 1, "merged");
        }
        let r = report(c);
        assert_eq!(r.catalogs, ["v1:a", "v2:b"]);
        let costs = &r.total.cost_per_landed_change.by_catalog;
        assert_eq!(costs.len(), 2);
        assert_eq!(
            (
                costs[0].micro_usd,
                costs[0].landed_runs,
                costs[0].per_landed_change_micro_usd
            ),
            (5, 2, 3)
        );
        assert!(costs[0].lower_bound);
        assert!(!costs[1].lower_bound);
        assert!(r.total.cost_per_landed_change.tokens.lower_bound);
        assert!(r.accounts[0].tokens.lower_bound);
        assert!(
            r.groups[0]
                .measures
                .cost_per_landed_change
                .tokens
                .lower_bound
        );
    });
}

#[test]
fn report_window_uses_first_record_and_inclusive_days() {
    with_chain(|c| {
        for (run, at) in [
            ("before", "2026-12-17T23:59:59Z"),
            ("inside", "2026-12-18T00:00:00Z"),
            ("after", AT),
        ] {
            intent(c, run, 1, None, false, at);
            outcome(c, run, 1, None, "witness-not-requested");
        }
        let window = Window {
            since: Some("2026-12-18".into()),
            until: Some("2026-12-18".into()),
        };
        let facts = fold::facts(c, &window);
        assert_eq!(facts.runs.len(), 1);
        assert_eq!(facts.runs[0].id, "inside");
        assert_eq!(
            fold::facts(
                c,
                &Window {
                    since: window.since,
                    until: None
                }
            )
            .runs
            .len(),
            2
        );
        assert_eq!(
            fold::facts(
                c,
                &Window {
                    since: None,
                    until: window.until
                }
            )
            .runs
            .len(),
            2
        );
    });
}

#[test]
fn report_loop_groups_runs_by_invocation_and_none() {
    with_chain(|c| {
        for run in ["looped", "manual"] {
            attempt(c, run, 1, None, 1);
        }
        loop_record(c, "looped", "invocation-1");
        let facts = vec![("repo".into(), fold::facts(c, &Window::default()))];
        let r = fold::report(&facts, true);
        assert_eq!(r.loops_cost_not_recorded, 1);
        assert_eq!(r.groups.len(), 2);
        assert_eq!(
            r.groups
                .iter()
                .map(|g| g.dimensions.r#loop.as_deref().unwrap())
                .collect::<Vec<_>>(),
            ["invocation-1", "none"]
        );
        assert!(r.groups.iter().all(|g| g.measures.runs == 1));
        assert_eq!(fold::report(&facts, false).groups.len(), 1);
    });
}

#[test]
fn report_recorded_words_and_catalogs_are_values_not_json_keys() {
    fn check(value: &serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, value) in map {
                    assert!(
                        key.starts_with(|c: char| c.is_ascii_lowercase())
                            && key.chars().all(|c| c.is_ascii_alphanumeric()),
                        "invalid JSON member: {key}"
                    );
                    check(value);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(check),
            _ => {}
        }
    }
    with_chain(|c| {
        attempt(c, "key", 1, Some("api-key"), 12);
        end(c, "key", 1, "merged");
        attempt(c, "subscription", 1, Some("subscription"), 99);
        end(c, "subscription", 1, "merged");
        attempt(c, "unknown", 1, None, 99);
        end(c, "unknown", 1, "merged");
        intent(c, "old", 1, None, false, AT);
        outcome(c, "old", 1, None, "witness-not-requested");
        attempt(c, "failed", 1, None, 99);
        let value = serde_json::to_value(report(c)).unwrap();
        check(&value);
        assert_eq!(
            value["accounts"][0]["cost"][0],
            json!({"catalog": "v1:digest", "microUsd": 12})
        );
        assert!(
            value["total"]["notRecorded"]
                .as_array()
                .unwrap()
                .contains(&json!({"word": "usage-not-recorded", "count": 1}))
        );
        assert_eq!(value["total"]["neverLanded"][0]["standing"], "not-accepted");
    });
}
