//! Spec 199: what erased evidence, an approval on an erased basis and a change
//! request erased afterwards do to a recorded admission.

use super::*;
use statecraft_envelope::hash::Codec;

/// An artifact with its verdict and its kept bytes.
#[derive(Clone, Copy)]
struct Artifact {
    id: Hash,
    verdict: Hash,
    kept: Cid,
}

/// A scope told step by step, under a policy that needs intact evidence, a
/// receipt and one approval.
struct Story {
    s: Scope,
    set: VerifiedRootSet,
    policy: AdmissionPolicy,
    decisions: Vec<Hash>,
    received: i64,
    /// Whether an attestation signs the link to its kept bytes.
    link: bool,
}

fn refuse(reasons: &[RefusalCode]) -> Admission {
    Admission::refuse(reasons.to_vec())
}

fn erased(names: &[&str]) -> RefusalCode {
    RefusalCode::IncompleteEvidence {
        missing: names.iter().map(|n| format!("{n}: erased")).collect(),
    }
}

fn no_receipt() -> RefusalCode {
    RefusalCode::MissingRequiredArtifact {
        evidence_type: "receipt".into(),
    }
}

const NO_APPROVAL: RefusalCode = RefusalCode::ApprovalsInsufficient { have: 0, need: 1 };

impl Story {
    fn new() -> Story {
        let owner = signer("statecraft TEST-ONLY bundle owner root: public, never production");
        let issuer =
            signer("statecraft TEST-ONLY bundle platform issuer: public, never production");
        let policy = AdmissionPolicy {
            min_approvals: 1,
            require_integrity: true,
            require_artifacts: vec!["receipt".into()],
            ..AdmissionPolicy::permissive()
        };
        Story {
            set: pinned(&owner, &issuer, SCOPE),
            s: Scope::new(issuer),
            policy,
            decisions: Vec::new(),
            received: 0,
            link: true,
        }
    }

    /// Receive an artifact about `subject`: whether its bytes are intact, and
    /// whether its attestation signs the type.
    fn receive_about(&mut self, subject: Hash, kind: &str, intact: bool, signed: bool) -> Artifact {
        self.received += 1;
        let bytes = format!("artifact {}", self.received).into_bytes();
        let kept = Cid {
            codec: Codec::Raw,
            hash: Hash::of(&bytes),
        };
        let native = Value::map()
            .with("cid", Value::text(kept.to_string_key()))
            .unwrap();
        let reference = Value::map()
            .with("evidence_type", Value::text(kind))
            .unwrap()
            .with("native", native)
            .unwrap();
        let claim = Value::map().with("reference", reference).unwrap();
        let mut extra = BTreeMap::new();
        if signed {
            extra.insert("statecraft_evidence_type".into(), Value::text(kind));
        }
        if self.link {
            extra.insert("statecraft_retained_artifact".into(), Value::Link(kept));
        }
        let id = self.s.attest_with(None, subject, ARTIFACT, claim, extra);
        let read: &[u8] = if intact { &bytes } else { b"other bytes" };
        let mut verdict = statecraft_envelope::verdict::verify_artifact(
            &statecraft_envelope::reference::Reference::over_file_bytes(kind, "1", &bytes),
            Some(read),
            None,
            &statecraft_envelope::roots::RootSet::empty(),
        );
        // Not this build's version: a recorded vector must outlive a release.
        verdict.verifier.version = "1".into();
        let verdict = self
            .s
            .attest_about(id, EVIDENCE_VERDICT, verdict.to_claim());
        Artifact { id, verdict, kept }
    }

    fn receive(&mut self, kind: &str) -> Artifact {
        self.receive_about(self.s.revision, kind, true, true)
    }

    fn decide(&mut self, predicate: &str, who: &str, basis: &[Hash]) -> Hash {
        let basis = basis.iter().map(|b| Value::text(b.to_hex())).collect();
        let claim = Value::map()
            .with(
                "reviewer",
                Principal::new(PrincipalKind::Human, who).to_value(),
            )
            .unwrap()
            .with("revision", Value::text(self.s.revision.to_hex()))
            .unwrap()
            .with("basis", Value::Array(basis))
            .unwrap();
        let id = self.s.attest(predicate, claim);
        self.decisions.push(id);
        id
    }

    fn approve(&mut self, who: &str, basis: &[Hash]) -> Hash {
        self.decide(APPROVAL, who, basis)
    }

    fn request(&mut self, who: &str, basis: &[Hash]) -> Hash {
        self.decide(CHANGE_REQUEST, who, basis)
    }

    fn evaluate_about(&mut self, subject: Hash, answer: &Admission) -> Hash {
        let claim = policy_eval_claim(policy_digest(&self.policy), &[], answer, None);
        self.s.attest_about(subject, POLICY_EVAL, claim)
    }

    /// The cell records `answer`.
    fn record(&mut self, answer: &Admission) -> Hash {
        self.evaluate_about(self.s.revision, answer)
    }

    fn bundle(&self, admission: Option<Hash>) -> DecisionBundle {
        self.s
            .bundle(self.set.digest, admission, self.decisions.clone())
    }

    fn read(&self, admission: Hash) -> statecraft_envelope::bundle::Verification {
        let v = verify(
            &self.bundle(Some(admission)),
            &self.set,
            SCOPE,
            Some(&self.policy),
        );
        assert_eq!(v.divergence, None);
        v
    }

    /// The reader's answer, and the dry-run's inputs, both give exactly
    /// `answer`, and no other that `others` lists.
    fn gives(mut self, case: &str, answer: Admission) {
        for other in [
            Admission::Admit,
            refuse(&[NO_APPROVAL]),
            refuse(&[no_receipt()]),
            refuse(&[erased(&["receipt"])]),
        ] {
            if other != answer {
                let id = self.record(&other);
                assert!(!reproduced(&self.read(id)), "{case}: {other:?}");
            }
        }
        let id = self.record(&answer);
        let v = self.read(id);
        assert!(reproduced(&v), "{case}: {:?}", v.admission);
        assert_eq!(v.passes(), answer == Admission::Admit, "{case}");
        let read = admission_inputs(&self.bundle(Some(id))).unwrap();
        let again = statecraft_envelope::admission::evaluate(
            &self.policy,
            &statecraft_envelope::admission::AdmissionInput {
                verdicts: &read.verdicts,
                decisions: &read.evaluated,
                submitter: &statecraft_envelope::via::Submitter::new(
                    Principal::new(PrincipalKind::Human, "sam"),
                    None,
                )
                .unwrap(),
                registration: self.s.revision,
                prescreen: read.prescreen.clone(),
                erased_evidence: &read.erased_evidence,
            },
        );
        assert_eq!(again, answer, "{case}: the dry-run");
    }
}

fn reproduced(v: &statecraft_envelope::bundle::Verification) -> bool {
    matches!(v.admission, AdmissionCheck::Reproduced { .. })
}

/// The reason an admission is not reproduced.
fn unreproduced(v: &statecraft_envelope::bundle::Verification) -> &str {
    let AdmissionCheck::NotReproduced(why) = &v.admission else {
        panic!("{:?}", v.admission);
    };
    why
}

fn diverged(v: &statecraft_envelope::bundle::Verification) -> bool {
    matches!(v.admission, AdmissionCheck::Diverged { .. })
}

/// Section 3.2: each object of the evidence, erased alone or with others,
/// refuses, and the type is read from whatever still states it.
#[test]
fn erased_evidence_refuses_by_the_type_that_is_still_stated() {
    type Erase = fn(&mut Scope, Artifact);
    let bytes: Erase = |s, a| erase(s, a.kept);
    let claim: Erase = |s, a| erase_claim(s, a.id);
    let verdict: Erase = |s, a| erase_claim(s, a.verdict);
    for (case, what, signed, named) in [
        ("bytes", &[bytes][..], false, "receipt"),
        ("claim", &[claim], false, "receipt"),
        ("verdict", &[verdict], false, "receipt"),
        ("both", &[claim, verdict], true, "receipt"),
        ("both", &[claim, verdict], false, "evidence of unknown type"),
    ] {
        for intact in [true, false] {
            let mut t = Story::new();
            let a = t.receive_about(t.s.revision, "receipt", intact, signed);
            for e in what {
                e(&mut t.s, a);
            }
            t.approve("ann", &[]);
            t.gives(case, refuse(&[no_receipt(), erased(&[named])]));
        }
    }
}

/// Section 3.3: only an artifact of the same type, received after the first
/// erasure, replaces what was erased, and it is judged as any other.
#[test]
fn erased_evidence_is_replaced_only_by_its_type_received_afterwards() {
    let integrity = || RefusalCode::RequiredDimensionNotPassed {
        dimension: "integrity".into(),
        value: "fail".into(),
    };
    for intact in [true, false] {
        // Received before the erasure.
        let mut t = Story::new();
        let a = t.receive_about(t.s.revision, "receipt", intact, true);
        t.receive("receipt");
        erase(&mut t.s, a.kept);
        t.approve("ann", &[]);
        t.gives("before", refuse(&[erased(&["receipt"])]));

        // Received after it, or between two erasures.
        for twice in [false, true] {
            let mut t = Story::new();
            let a = t.receive_about(t.s.revision, "receipt", intact, true);
            erase(&mut t.s, a.kept);
            t.receive("receipt");
            if twice {
                erase_claim(&mut t.s, a.id);
                erase_claim(&mut t.s, a.verdict);
            }
            t.approve("ann", &[]);
            t.gives("after", Admission::Admit);
        }

        // One of another type, and one about another revision.
        let mut t = Story::new();
        let a = t.receive_about(t.s.revision, "receipt", intact, true);
        erase(&mut t.s, a.kept);
        t.receive("report");
        t.receive_about(Hash::of(b"another"), "receipt", true, true);
        t.approve("ann", &[]);
        t.gives("other", refuse(&[no_receipt(), erased(&["receipt"])]));
    }

    // A replacement that fails.
    let mut t = Story::new();
    let a = t.receive("receipt");
    erase(&mut t.s, a.kept);
    t.receive_about(t.s.revision, "receipt", false, true);
    t.approve("ann", &[]);
    t.gives("failing", refuse(&[integrity()]));

    // A replacement that is erased too is erased evidence of its own.
    let mut t = Story::new();
    let a = t.receive("receipt");
    erase(&mut t.s, a.kept);
    let b = t.receive("receipt");
    erase(&mut t.s, b.kept);
    t.approve("ann", &[]);
    t.gives("erased too", refuse(&[no_receipt(), erased(&["receipt"])]));

    // Nothing replaces what has no known type.
    let mut t = Story::new();
    let a = t.receive_about(t.s.revision, "receipt", true, false);
    erase_claim(&mut t.s, a.id);
    erase_claim(&mut t.s, a.verdict);
    t.receive("receipt");
    t.approve("ann", &[]);
    t.gives("unknown", refuse(&[erased(&["evidence of unknown type"])]));
}

/// Section 3.2 item 3: one reason, last, that names each artifact in the order
/// of the scope, under every version of the policy.
#[test]
fn erased_evidence_is_one_reason_last_in_scope_order() {
    let mut t = Story::new();
    let kinds = ["report", "receipt", "audit", "receipt"];
    let all: Vec<Artifact> = kinds.iter().map(|k| t.receive(k)).collect();
    for a in all.iter().rev() {
        erase(&mut t.s, a.kept);
    }
    for version in [None, Some(2), Some(3)] {
        let mut t = Story {
            s: Scope {
                issuer: signer(
                    "statecraft TEST-ONLY bundle platform issuer: public, never production",
                ),
                entries: t.s.entries.clone(),
                objects: t.s.objects.clone(),
                tombstones: t.s.tombstones.clone(),
                revision: t.s.revision,
                attestations: Vec::new(),
            },
            set: t.set.clone(),
            policy: t.policy.clone(),
            decisions: Vec::new(),
            received: 9,
            link: true,
        };
        t.policy.policy_version = version;
        t.gives(
            "order",
            refuse(&[no_receipt(), NO_APPROVAL, erased(&kinds)]),
        );
    }
}

/// Section 3.1: what is erased after the admission takes nothing from it, and
/// where it can no longer be read the admission is not reproduced.
#[test]
fn erased_later_than_the_admission_takes_nothing_from_it() {
    let story = || {
        let mut t = Story::new();
        let a = t.receive_about(t.s.revision, "receipt", true, false);
        t.approve("ann", &[a.verdict, a.id]);
        let id = t.record(&Admission::Admit);
        (t, a, id)
    };
    let (mut t, a, id) = story();
    erase(&mut t.s, a.kept);
    erase_claim(&mut t.s, a.id);
    let v = t.read(id);
    assert!(v.passes() && !v.decisions[0].basis_erased);

    let (mut t, a, id) = story();
    erase_claim(&mut t.s, a.verdict);
    let why = t.read(id);
    assert!(unreproduced(&why).ends_with("is tombstoned"));
    assert!(admission_inputs(&t.bundle(Some(id))).is_err());
    // Named by no admission, everything is before the end of the entries.
    let read = admission_inputs(&t.bundle(None)).unwrap();
    assert_eq!(read.erased_evidence, ["receipt: erased"]);
    assert!(read.decisions[0].basis_erased);

    // The type was still stated when the refusal was recorded.
    let mut t = Story::new();
    let a = t.receive_about(t.s.revision, "receipt", true, false);
    erase(&mut t.s, a.kept);
    t.approve("ann", &[]);
    let id = t.record(&refuse(&[no_receipt(), erased(&["receipt"])]));
    assert!(reproduced(&t.read(id)));
    erase_claim(&mut t.s, a.id);
    erase_claim(&mut t.s, a.verdict);
    let v = t.read(id);
    assert!(unreproduced(&v).contains("what states the evidence type"));

    // Only the claim said whose the erased bytes were: neither an honest
    // refusal nor an `admit` over them is judged once it is erased too.
    for answer in [
        refuse(&[no_receipt(), erased(&["receipt"])]),
        Admission::Admit,
    ] {
        let mut t = Story::new();
        t.link = false;
        let a = t.receive("receipt");
        erase(&mut t.s, a.kept);
        t.approve("ann", &[]);
        let id = t.record(&answer);
        erase_claim(&mut t.s, a.id);
        let v = t.read(id);
        assert!(unreproduced(&v).contains("what names the kept bytes"));
    }
    // With every erased artifact accounted for, it is read as before.
    let mut t = Story::new();
    let b = t.receive("report");
    erase(&mut t.s, b.kept);
    t.receive("report");
    t.link = false;
    let a = t.receive("receipt");
    t.approve("ann", &[]);
    let id = t.record(&Admission::Admit);
    erase_claim(&mut t.s, a.id);
    assert!(t.read(id).passes());

    // So was that of the artifact that may have replaced it.
    let mut t = Story::new();
    let a = t.receive("receipt");
    erase(&mut t.s, a.kept);
    let b = t.receive_about(t.s.revision, "receipt", true, false);
    t.approve("ann", &[]);
    let id = t.record(&Admission::Admit);
    assert!(t.read(id).passes());
    erase_claim(&mut t.s, b.id);
    assert!(t.read(id).passes());
    erase_claim(&mut t.s, b.verdict);
    let v = t.read(id);
    assert!(unreproduced(&v).ends_with("is tombstoned"));
}

/// Section 3.4: an approval counts for nothing when anything it rested on is
/// erased, replaced or not, and is marked; another approval still counts.
#[test]
fn erased_basis_leaves_an_approval_uncounted() {
    #[derive(Debug)]
    enum Rests {
        Verdict,
        Bytes,
        Artifact,
        Evaluation,
    }
    for rests in [
        Rests::Verdict,
        Rests::Bytes,
        Rests::Artifact,
        Rests::Evaluation,
    ] {
        for another in [false, true] {
            let mut t = Story::new();
            let a = t.receive("receipt");
            let seen = t.record(&refuse(&[NO_APPROVAL]));
            let basis = match rests {
                Rests::Artifact => a.id,
                Rests::Evaluation => seen,
                Rests::Verdict | Rests::Bytes => a.verdict,
            };
            let approval = t.approve("rae", &[basis]);
            if another {
                t.approve("kim", &[]);
            }
            match rests {
                Rests::Evaluation => erase_claim(&mut t.s, seen),
                Rests::Verdict => erase_claim(&mut t.s, a.verdict),
                _ => erase(&mut t.s, a.kept),
            }
            if !matches!(rests, Rests::Evaluation) {
                t.receive("receipt");
            }
            let id = t.record(&Admission::Admit);
            let v = t.read(id);
            let marked: Vec<Hash> = v
                .decisions
                .iter()
                .filter(|d| d.basis_erased)
                .map(|d| d.id)
                .collect();
            assert_eq!(marked, [approval], "{rests:?}");
            let answer = if another {
                Admission::Admit
            } else {
                refuse(&[NO_APPROVAL])
            };
            t.gives(&format!("{rests:?} {another}"), answer);
        }
    }
}

/// Section 3.4: what another revision's record or an absent one says of an
/// approval is as before.
#[test]
fn erased_basis_of_another_revision_changes_nothing() {
    let mut t = Story::new();
    t.receive("receipt");
    let elsewhere = Hash::of(b"another");
    let a = t.receive_about(elsewhere, "receipt", true, true);
    let seen = t.evaluate_about(elsewhere, &Admission::Admit);
    erase(&mut t.s, a.kept);
    erase_claim(&mut t.s, seen);
    t.approve("rae", &[a.verdict, a.id, seen, Hash::of(b"absent")]);
    t.gives("another", Admission::Admit);
}

/// Section 3.4: the submitter's own approval refuses where the policy forbids
/// one, and no longer once its basis is erased.
#[test]
fn erased_basis_ends_the_refusal_of_a_submitters_own_approval() {
    for gone in [false, true] {
        let mut t = Story::new();
        t.policy.approver_may_not_be_submitter = true;
        t.receive("receipt");
        let seen = t.record(&refuse(&[NO_APPROVAL]));
        t.approve("sam", &[seen]);
        t.approve("rae", &[]);
        if gone {
            erase_claim(&mut t.s, seen);
            t.gives("own", Admission::Admit);
        } else {
            t.gives("own", refuse(&[RefusalCode::ApproverIsSubmitter]));
        }
    }
}

/// Section 3.4: a change request on an erased basis still cancels.
#[test]
fn erased_basis_keeps_a_change_request() {
    let mut t = Story::new();
    t.receive("receipt");
    let seen = t.record(&refuse(&[NO_APPROVAL]));
    t.approve("rae", &[]);
    t.request("rae", &[seen]);
    erase_claim(&mut t.s, seen);
    t.gives("change request", refuse(&[NO_APPROVAL]));
}

/// Section 3.5: an admission that only an earlier set of rules gives is not
/// reproduced and names what was erased; any other difference diverges.
#[test]
fn erased_evidence_recorded_without_the_rules_is_not_reproduced() {
    let story = || {
        let mut t = Story::new();
        let a = t.receive("receipt");
        t.approve("rae", &[a.verdict]);
        erase(&mut t.s, a.kept);
        (t, a)
    };
    // Neither rule.
    let (mut t, a) = story();
    let id = t.record(&Admission::Admit);
    let v = t.read(id);
    let why = unreproduced(&v);
    assert!(why.contains("without the rules for erased evidence"));
    assert!(why.ends_with(&a.id.to_hex()), "{why}");
    assert!(!v.passes());
    // The first rule alone.
    let (mut t, _) = story();
    let id = t.record(&refuse(&[no_receipt(), erased(&["receipt"])]));
    let v = t.read(id);
    assert!(unreproduced(&v).contains("without the rule for an approval on an erased basis"));
    // Neither, and different in another way too.
    for answer in [
        refuse(&[no_receipt()]),
        refuse(&[erased(&["receipt"]), no_receipt()]),
        refuse(&[no_receipt(), erased(&["report"])]),
    ] {
        let (mut t, _) = story();
        let id = t.record(&answer);
        assert!(diverged(&t.read(id)), "{answer:?}");
    }
    // A cell without the rules could not read an erased verdict.
    let mut t = Story::new();
    let a = t.receive("receipt");
    t.approve("rae", &[]);
    erase_claim(&mut t.s, a.verdict);
    let id = t.record(&Admission::Admit);
    assert!(diverged(&t.read(id)));
    // With nothing erased by then, a wrong answer diverges as before.
    let mut t = Story::new();
    let a = t.receive("receipt");
    let id = t.record(&Admission::Admit);
    erase(&mut t.s, a.kept);
    assert!(diverged(&t.read(id)));
}

/// Section 3.6: a change request erased after the admission leaves it not
/// reproduced where someone may have made it so, and diverged where nobody can
/// have.
#[test]
fn erased_later_a_change_request_is_judged_by_who_may_have_made_it() {
    // The people who approve and request, `!` for a request erased afterwards,
    // the recorded count, and the answer: `=` where the rules give the count
    // themselves, `?` where some maker explains it, `!` where none does.
    for (steps, have, answer) in [
        (&["rae+", "lee-!"][..], 1, "?"),
        (&["rae+", "lee-!"], 0, "="),
        (&["rae+", "kim+", "lee-!"], 1, "?"),
        (&["rae+", "kim+", "lee-!", "lee-!"], 1, "?"),
        (&["rae+", "kim+", "ann+", "lee-!"], 1, "!"),
        (&["rae+", "kim+", "lee-!", "ann+"], 1, "="),
        (&["rae+", "lee-!", "kim+"], 1, "="),
        (&["rae+", "rae-", "lee-!"], 1, "!"),
        (&["rae+", "lee-!"], 2, "!"),
    ] {
        let mut t = Story::new();
        t.policy.min_approvals = 3;
        t.receive("receipt");
        let mut late = Vec::new();
        for step in steps {
            let who = &step[..3];
            if step[3..].starts_with('+') {
                t.approve(who, &[]);
            } else {
                let id = t.request(who, &[]);
                if step.ends_with('!') {
                    late.push(id);
                }
            }
        }
        let id = t.record(&refuse(&[RefusalCode::ApprovalsInsufficient {
            have,
            need: 3,
        }]));
        for l in &late {
            erase_claim(&mut t.s, *l);
        }
        let v = t.read(id);
        let case = format!("{steps:?} {have}");
        match answer {
            "=" => assert!(reproduced(&v), "{case}: {:?}", v.admission),
            "?" => {
                let why = unreproduced(&v);
                assert!(late.iter().all(|l| why.contains(&l.to_hex())), "{case}");
            }
            _ => assert!(diverged(&v), "{case}: {:?}", v.admission),
        }
    }

    // Together with an admission recorded without the rules.
    let mut t = Story::new();
    let a = t.receive("receipt");
    t.approve("rae", &[a.verdict]);
    erase(&mut t.s, a.kept);
    let l = t.request("lee", &[]);
    let id = t.record(&Admission::Admit);
    erase_claim(&mut t.s, l);
    let v = t.read(id);
    let why = unreproduced(&v);
    assert!(why.contains("a change request was erased after the admission"));
    assert!(why.contains("without the rules"));

    // Erased before the admission, it cancels every earlier approval.
    let mut t = Story::new();
    t.receive("receipt");
    t.approve("rae", &[]);
    let l = t.request("lee", &[]);
    erase_claim(&mut t.s, l);
    let id = t.record(&Admission::Admit);
    assert!(diverged(&t.read(id)));
}

/// Section 3.6: with more choices than are tried, nothing is called diverged.
#[test]
fn erased_later_with_too_many_makers_says_so() {
    let mut t = Story::new();
    t.policy.min_approvals = 99;
    t.receive("receipt");
    for n in 0..8 {
        t.approve(&format!("p{n:02}"), &[]);
    }
    let late: Vec<Hash> = (0..8).map(|_| t.request("lee", &[])).collect();
    let id = t.record(&Admission::Admit);
    for l in &late {
        erase_claim(&mut t.s, *l);
    }
    let v = t.read(id);
    assert!(unreproduced(&v).contains("too many"));
}

/// Section 3.9: the platform's recorded answers, each reproduced but the one
/// whose verdict can no longer be read.
#[test]
fn erased_evidence_the_platform_recorded_is_reproduced() {
    let file = vector(3);
    let policy: AdmissionPolicy = serde_json::from_value(file["policy"].clone()).unwrap();
    let set = RootSetV2::parse(&serde_json::to_vec(&file["root_set"]).unwrap()).unwrap();
    let set = set.verify().unwrap();
    let bytes = |name: &serde_json::Value| {
        let hex = file["bytes"][name.as_str().unwrap()].as_str().unwrap();
        let byte = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        (0..hex.len()).step_by(2).map(byte).collect::<Vec<u8>>()
    };
    let cases = file["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 12);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let mut b = c["bundle"].clone();
        for list in ["entries", "tombstones"] {
            let all: Vec<_> = b[list].as_array().unwrap().iter().map(bytes).collect();
            b[list] = serde_json::json!(all);
        }
        let objects: BTreeMap<String, Vec<u8>> = b["objects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| {
                let key = k.as_str().unwrap();
                let hash = key.split_once(':').unwrap().1;
                (key.to_string(), bytes(&serde_json::json!(hash)))
            })
            .collect();
        b["objects"] = serde_json::json!(objects);
        let b = DecisionBundle::parse(&serde_json::to_vec(&b).unwrap()).unwrap();
        let v = verify(
            &b,
            &set,
            file["issuer_scope"].as_str().unwrap(),
            Some(&policy),
        );
        assert_eq!(v.divergence, None, "{name}");
        if name == "verdict-claim-erased-after-the-admission" {
            assert!(unreproduced(&v).ends_with("is tombstoned"), "{name}");
            continue;
        }
        let decision = c["recorded"]["decision"].as_str().unwrap().to_string();
        assert_eq!(
            v.admission,
            AdmissionCheck::Reproduced { decision },
            "{name}"
        );
    }
}

/// Spec 203 section 3.1: a bundle that carries erased objects gives the answer
/// of the same bundle without them.
#[test]
fn erased_objects_a_bundle_carries_change_no_answer() {
    let show = |v: &statecraft_envelope::bundle::Verification| {
        format!(
            "passes={} divergence={:?} admission={:?}",
            v.passes(),
            v.divergence,
            v.admission
        )
    };
    let dry = |t: &Story, b: &DecisionBundle| match admission_inputs(b) {
        Err(e) => format!("does not resolve: {e}"),
        Ok(read) => format!(
            "{:?}",
            statecraft_envelope::admission::evaluate(
                &t.policy,
                &statecraft_envelope::admission::AdmissionInput {
                    verdicts: &read.verdicts,
                    decisions: &read.evaluated,
                    submitter: &statecraft_envelope::via::Submitter::new(
                        Principal::new(PrincipalKind::Human, "sam"),
                        None,
                    )
                    .unwrap(),
                    registration: t.s.revision,
                    prescreen: read.prescreen.clone(),
                    erased_evidence: &read.erased_evidence,
                },
            )
        ),
    };
    type Case = fn(&mut Story) -> (BTreeMap<String, Vec<u8>>, Hash);
    let cases: [(&str, Case); 9] = [
        ("change request erased BEFORE, cell admits", |t| {
            t.receive("receipt");
            t.approve("rae", &[]);
            let l = t.request("lee", &[]);
            let kept = t.s.objects.clone();
            erase_claim(&mut t.s, l);
            (kept, t.record(&Admission::Admit))
        }),
        ("change request erased BEFORE, cell refuses", |t| {
            t.receive("receipt");
            t.approve("rae", &[]);
            let l = t.request("lee", &[]);
            let kept = t.s.objects.clone();
            erase_claim(&mut t.s, l);
            (kept, t.record(&refuse(&[NO_APPROVAL])))
        }),
        ("change request erased AFTER, cell admits", |t| {
            t.receive("receipt");
            t.approve("rae", &[]);
            let l = t.request("lee", &[]);
            let id = t.record(&Admission::Admit);
            let kept = t.s.objects.clone();
            erase_claim(&mut t.s, l);
            (kept, id)
        }),
        ("approval erased BEFORE, cell admits", |t| {
            t.receive("receipt");
            let l = t.approve("rae", &[]);
            let kept = t.s.objects.clone();
            erase_claim(&mut t.s, l);
            (kept, t.record(&Admission::Admit))
        }),
        ("approval erased AFTER, cell admits", |t| {
            t.receive("receipt");
            let l = t.approve("rae", &[]);
            let id = t.record(&Admission::Admit);
            let kept = t.s.objects.clone();
            erase_claim(&mut t.s, l);
            (kept, id)
        }),
        ("verdict erased BEFORE, cell admits", |t| {
            let a = t.receive("receipt");
            t.approve("rae", &[]);
            let kept = t.s.objects.clone();
            erase_claim(&mut t.s, a.verdict);
            (kept, t.record(&Admission::Admit))
        }),
        ("verdict erased AFTER, cell admits", |t| {
            let a = t.receive("receipt");
            t.approve("rae", &[]);
            let id = t.record(&Admission::Admit);
            let kept = t.s.objects.clone();
            erase_claim(&mut t.s, a.verdict);
            (kept, id)
        }),
        ("registration erased AFTER, cell admits", |t| {
            t.receive("receipt");
            t.approve("rae", &[]);
            let id = t.record(&Admission::Admit);
            let kept = t.s.objects.clone();
            erase_entry_payload(&mut t.s, 0);
            (kept, id)
        }),
        ("approval attestation erased AFTER, cell admits", |t| {
            t.receive("receipt");
            let l = t.approve("rae", &[]);
            let id = t.record(&Admission::Admit);
            let kept = t.s.objects.clone();
            erase_attestation(&mut t.s, l);
            (kept, id)
        }),
    ];
    for (name, case) in cases {
        let mut t = Story::new();
        let (kept, id) = case(&mut t);
        let mut b = t.bundle(Some(id));
        let read = |b: &DecisionBundle| {
            let v = verify(b, &t.set, SCOPE, Some(&t.policy));
            (show(&v), v.tombstoned.clone(), dry(&t, b))
        };
        let gone = read(&b);
        for (k, v) in kept {
            b.objects.entry(k).or_insert(v);
        }
        let back = read(&b);
        assert_eq!(gone, back, "{name}");
    }
}

/// Spec 203 section 3.1: the same for the platform's own delegated bundles,
/// whose erased bytes are kept evidence and a decision's claim.
#[test]
fn erased_kept_bytes_a_bundle_carries_change_no_answer() {
    let (valid, _) = vectors();
    let policy = policy_v3(true);
    for (name, member) in [
        ("evidence-tombstoned", "artifacts"),
        ("decision-claim-tombstoned", "objects"),
    ] {
        let mut patch = case(&valid, name).clone();
        let gone = read_case(&valid, &patch, Some(&policy));
        let mut back = 0;
        for key in &gone.tombstoned {
            if let Some(bytes) = valid["valid"][member].get(key) {
                patch[member][key] = bytes.clone();
                back += 1;
            }
        }
        assert!(back > 0, "{name}: the bundle carries nothing erased");
        let v = read_case(&valid, &patch, Some(&policy));
        assert_eq!(format!("{v:?}"), format!("{gone:?}"), "{name}");
    }
}

/// Spec 203 section 3.1: content recorded again after its tombstone is read,
/// and erased again it is not, though the tombstone is the same fact.
#[test]
fn an_object_recorded_again_after_its_tombstone_is_read() {
    let mut t = Story::new();
    t.receive("receipt");
    t.approve("rae", &[]);
    let first = t.record(&Admission::Admit);
    let kept = t.s.objects.clone();
    erase_claim(&mut t.s, first);
    let again = t.record(&Admission::Admit);
    assert!(t.read(again).passes());
    erase_claim(&mut t.s, again);
    let mut b = t.bundle(Some(again));
    let gone = verify(&b, &t.set, SCOPE, Some(&t.policy));
    assert!(!gone.passes());
    for (k, v) in kept {
        b.objects.entry(k).or_insert(v);
    }
    let back = verify(&b, &t.set, SCOPE, Some(&t.policy));
    assert_eq!(format!("{back:?}"), format!("{gone:?}"));
}

/// Spec 203 section 3.2: a tombstone for one entry's payload alone gives one
/// answer, with the bytes and without them.
#[test]
fn a_tombstone_for_one_payload_is_a_divergence() {
    let mut t = Story::new();
    t.receive("receipt");
    t.approve("rae", &[]);
    let id = t.record(&Admission::Admit);
    let (entry, payload) = {
        let e = &t.s.entries[2];
        (e.hash(), e.body.payload)
    };
    let tombstone = Tombstone {
        target: payload,
        reason: EraseReason::Erasure,
        scope: TombstoneScope::Payload(entry),
    }
    .to_fact();
    t.s.tombstones.push(tombstone.canonical_bytes());
    t.s.append(&tombstone);
    let with = t.bundle(Some(id));
    let mut without = with.clone();
    without.objects.remove(&payload.to_string_key()).unwrap();
    for b in [&with, &without] {
        let v = verify(b, &t.set, SCOPE, Some(&t.policy));
        let why = v.divergence.unwrap();
        assert!(why.starts_with("entry 2: a tombstone erases"), "{why}");
        assert_eq!(admission_inputs(b).unwrap_err(), why);
    }
}

/// The vector the two commands are tested on: a change request erased before
/// the admission, in a bundle without its bytes and in one with them.
#[test]
fn the_vector_of_carried_erased_bytes_is_current() {
    let mut t = Story::new();
    t.receive("receipt");
    t.approve("rae", &[]);
    let change = t.request("lee", &[]);
    let kept = t.s.objects.clone();
    erase_claim(&mut t.s, change);
    let id = t.record(&Admission::Admit);
    let erased = t.bundle(Some(id));
    let mut carried = erased.clone();
    for (k, v) in kept {
        carried.objects.entry(k).or_insert(v);
    }
    assert_eq!(carried.objects.len(), erased.objects.len() + 1);
    let set = root_set(
        &signer("statecraft TEST-ONLY bundle owner root: public, never production"),
        &signer("statecraft TEST-ONLY bundle platform issuer: public, never production"),
        SCOPE,
    );
    let vector = serde_json::json!({
        "root_set": serde_json::from_slice::<serde_json::Value>(&set.to_bytes()).unwrap(),
        "policy": t.policy,
        "erased": delegated_bundle::to_json(&erased),
        "carried": delegated_bundle::to_json(&carried),
    });
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/vectors/erased-bytes-carried-v1.json"
    );
    if std::env::var("STATECRAFT_MINT_VECTORS").is_ok() {
        std::fs::write(path, serde_json::to_string(&vector).unwrap() + "\n").unwrap();
    }
    let recorded: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(recorded, vector);
}
