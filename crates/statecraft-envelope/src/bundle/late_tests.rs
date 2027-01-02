//! Spec 219 section 3.4 over whole bundles, once a delegated decision counts.
//! It counts nowhere but here: the hold of spec 179 section 3.2 is left out, and
//! the owner key set, which the reader does not supply yet, pins the credential
//! that the bundle's own chain record names.

use serde_json::json;

use super::super::{AdmissionCheck, verify_counting, verify_with};
use super::HostReading;
use crate::admission::{ChainRoot, DelegatedEvidence, OwnerKeySet, unheld};

#[path = "../../tests/support/delegated_bundle.rs"]
mod delegated_bundle;
#[path = "../../tests/support/delegated_setup.rs"]
mod delegated_setup;

use delegated_bundle::PLATFORM;
use delegated_setup::{
    Erased, Line, Setup, TENANT, TREE, accepted, built, judged_run, session, verdict,
};

fn pinning(evidence: &DelegatedEvidence) -> DelegatedEvidence {
    let keys = evidence.decisions.values().filter_map(|d| {
        let ChainRoot::Passkey(c) = &d.chain.as_ref()?.root else {
            return None;
        };
        Some(c.cose_key.clone())
    });
    DelegatedEvidence {
        owner_keys: Some(OwnerKeySet::new(keys)),
        ..evidence.clone()
    }
}

/// The admission as it reads once the decision can count.
fn admission(s: &Setup) -> AdmissionCheck {
    let b = built(s);
    let policy = Some(&b.policy);
    let reading = HostReading {
        tenant: Some(TENANT),
        kept: None,
    };
    let v = verify_counting(
        &b.bundle,
        &b.pinned,
        PLATFORM,
        policy,
        reading,
        &|policy, input, evidence, d| unheld(policy, input, &pinning(evidence), d),
    );
    assert_eq!(v.divergence, None);
    // Under the hold the same admission is what it was without this rule.
    let held = verify_with(&b.bundle, &b.pinned, PLATFORM, policy, reading).admission;
    let as_before = match &held {
        AdmissionCheck::Diverged { recorded, .. } => !s.refused && recorded == "admit",
        AdmissionCheck::Reproduced { decision } => s.refused && decision == "refuse",
        _ => false,
    };
    assert!(as_before, "{held:?}");
    v.admission
}

fn whole() -> Setup {
    Setup {
        records: judged_run(),
        ..Setup::default()
    }
}

fn with(change: impl FnOnce(&mut Setup)) -> AdmissionCheck {
    let mut s = whole();
    change(&mut s);
    admission(&s)
}

/// The admission is not reproduced, for a reason that names each of `parts`.
fn names(check: &AdmissionCheck, parts: &[&str]) {
    let AdmissionCheck::NotReproduced(why) = check else {
        panic!("{check:?}");
    };
    for part in parts {
        assert!(why.contains(part), "{why}");
    }
}

fn diverges(check: &AdmissionCheck) {
    assert!(
        matches!(check, AdmissionCheck::Diverged { .. }),
        "{check:?}"
    );
}

fn reproduced(check: &AdmissionCheck, word: &str) {
    assert!(
        matches!(check, AdmissionCheck::Reproduced { decision } if decision == word),
        "{check:?}"
    );
}

const LATER: &str = "the admission follows from the records before it; a later record speaks \
    against it: ";

fn kept(line: &Line) -> String {
    crate::hash::Hash::of(&line.bytes()).to_hex()
}

fn findings() -> Line {
    verdict(25, "findings", "strict", &judged_run()[1].digest())
}

fn other_record(second: u32) -> Line {
    Line::new("review-decision", second, json!({"value": "land"}))
}

/// Findings after the admission are named, also among other later records;
/// before it they are what the cell should have read.
#[test]
fn every_finding_after_the_admission_is_named_and_one_before_it_diverges() {
    reproduced(&with(|_| {}), "admit");
    reproduced(&with(|s| s.later = vec![other_record(25)]), "admit");
    let named = [LATER, &kept(&findings()), "run-record, review-verdict"];
    names(&with(|s| s.later = vec![findings()]), &named);
    let among = vec![
        other_record(24),
        other_record(25),
        findings(),
        other_record(27),
        other_record(28),
    ];
    names(&with(|s| s.later = among), &named);
    diverges(&with(|s| s.records.push(findings())));
    // An admission that did not follow from the records before it either.
    diverges(&with(|s| {
        s.records.truncate(2);
        s.later = vec![findings()];
    }));
}

/// A revocation speaks against it as a finding does, by the time of its entry.
#[test]
fn every_finding_rule_holds_for_a_later_revocation() {
    names(
        &with(|s| s.revoked_later = true),
        &[LATER, "(delegation.revoked)"],
    );
    diverges(&with(|s| s.revoked = true));
}

/// The facts of a host key enrolled by an act speak by the time of their entry
/// too: one revoked afterwards no longer carries its host's records, and one
/// enrolled afterwards carries them for the first time.
#[test]
fn every_finding_rule_holds_for_a_host_key_enrolled_or_revoked_later() {
    let keys = |enrolled, revoked| move |s: &mut Setup| s.by_act = Some((enrolled, revoked));
    let refused = |enrolled, revoked| {
        move |s: &mut Setup| {
            s.refused = true;
            s.by_act = Some((enrolled, revoked));
        }
    };
    reproduced(&with(keys(4, None)), "admit");
    names(&with(keys(4, Some(5_000))), &[LATER, "(host.key-revoked)"]);
    diverges(&with(keys(4, Some(5))));

    names(&with(refused(5_000, None)), &[LATER, "(host.key-enrolled)"]);
    diverges(&with(refused(4, None)));
    // Enrolled and revoked afterwards, it carried them at no time that counts.
    reproduced(&with(refused(5_000, Some(6_000))), "refuse");
    // The rule is read only where the whole bundle does not give the answer.
    reproduced(&with(keys(5_000, None)), "admit");
}

/// An author whose records came in later, and the other direction: a judge's
/// record that came in later makes a decision count that did not.
#[test]
fn every_author_after_the_admission_is_named() {
    let second = || {
        let mut own = session(23, "judge").second();
        own.signed = None;
        vec![
            own.clone(),
            session(23, "judge").second(),
            accepted(2, 24, TREE).second(),
        ]
    };
    let acceptance = kept(&accepted(2, 24, TREE).second());
    names(&with(|s| s.later = second()), &[LATER, &acceptance]);
    diverges(&with(|s| s.records.extend(second())));

    let late = |s: &mut Setup| {
        s.refused = true;
        s.later = s.records.split_off(2);
    };
    names(&with(late), &[LATER, &kept(&judged_run()[2])]);
    reproduced(
        &with(|s| {
            s.refused = true;
            s.records.truncate(2);
        }),
        "refuse",
    );
}

/// A record erased after the admission is named where something it may have said
/// gives what was recorded; otherwise, and erased before it, it excuses nothing.
#[test]
fn every_finding_and_author_erased_after_the_admission_excuses_only_what_it_can_explain() {
    const ERASED: &str = "erased after it, which can no longer be read: ";
    for which in [vec![0], vec![1], vec![2], vec![1, 2], vec![0, 1, 2]] {
        let lines = judged_run();
        let ids: Vec<String> = which.iter().map(|i| kept(&lines[*i])).collect();
        let mut parts = vec![ERASED];
        parts.extend(ids.iter().map(String::as_str));
        names(&with(|s| s.gone_later = which.clone()), &parts);
        // Erased before it. The record after it is evidence of the same type, so
        // the erasure by itself refuses nothing (spec 199 section 3.2).
        diverges(&with(|s| {
            s.gone = which.clone();
            s.records.push(other_record(26));
        }));
    }
    // One that need not have said anything of this.
    let beside = |s: &mut Setup| {
        s.records.push(other_record(26));
        s.gone_later = vec![3];
    };
    names(&with(beside), &[ERASED, &kept(&other_record(26))]);
    // Another finding still speaks against it, whatever the erased one said.
    diverges(&with(|s| {
        s.records.push(findings());
        s.gone_later = vec![2];
    }));
    // One erased record cannot have been both that are missing.
    diverges(&with(|s| {
        s.records.truncate(2);
        s.gone_later = vec![0];
    }));
    // One is erased before it, which the cell had to count as unread.
    diverges(&with(|s| {
        s.records.push(other_record(26));
        s.gone = vec![3];
        s.gone_later = vec![2];
    }));
    // An author's record was its own host's, which here is the judge's too, and
    // the kind is critical (spec 222 section 3.2).
    diverges(&with(|s| {
        s.critical = true;
        s.gone_later = vec![0];
    }));
    // What an artifact was is no longer said.
    diverges(&with(|s| s.erased = Erased::Kind));
}
