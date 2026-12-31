//! Spec 121 section 3.6 and section 3.13's relayed-act cases: the closed
//! table, the record check under the pinned issuer root, replay, the
//! operator set, the project map and the expected-state operands. Acts and
//! records are assembled from the envelope crate's own constructors; every
//! seed is a conspicuously public, test-only value.

#![cfg(unix)]

#[path = "support/passkey.rs"]
mod passkey;

use base64::Engine;
use serde_json::{Value as Json, json};
use statecraft_envelope::attestation::{
    PredicateType, Principal, PrincipalKind, UnsignedAttestation,
};
use statecraft_envelope::bundle::HUMAN_ACT;
use statecraft_envelope::cbor::{cid_of, encode};
use statecraft_envelope::entry::{EntryHash, UnsignedEntry};
use statecraft_envelope::fact::FactEnvelope;
use statecraft_envelope::hash::{Cid, Codec, Hash};
use statecraft_envelope::hlc::Hlc;
use statecraft_envelope::issuer::{
    Authorization, Enrolment, IssuerIdentity, IssuerPayload, OwnerRoot, RootSetV2,
    identity_created_fact,
};
use statecraft_envelope::roots::RootStatus;
use statecraft_envelope::sign::Signer;
use statecraft_envelope::value::Value;
use statecraft_host::dir::HostDir;
use statecraft_host::owed;
use statecraft_host::relay::{self, Answered, Context, HostUpdate, Invoke, Reply};
use statecraft_host::state::{Project, Reader, Reason};
use statecraft_host::update::{self, Channel, ChannelError, Updater};
use statecraft_hosted::hub::{Acked, Delivery, Outcome};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const T0: u64 = 1_790_000_000_000;
const CELL: &str = "https://cell.example";
const DELIVERY: &str = "1d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f";

fn repo() -> String {
    "11".repeat(32)
}

fn owner() -> Signer {
    Signer::from_seed(&[7; 32])
}

fn issuer() -> Signer {
    Signer::from_seed(&[9; 32])
}

fn at(ms: u64) -> Hlc {
    Hlc::new(T0 + ms, 0)
}

/// The public pin file enrolling `issuer()` in the platform scope.
fn pin_bytes() -> Vec<u8> {
    let issuer = issuer();
    let fact = identity_created_fact(&issuer.public(), at(0));
    let identity = IssuerIdentity::decode(&fact.canonical_bytes()).unwrap();
    let payload = IssuerPayload::Enrolment(Enrolment {
        issuer_id: identity.id,
        public_key: issuer.public(),
        scope: "platform".into(),
        not_before: Some(at(0)),
        not_after: None,
    });
    let signature = owner().sign(payload.kind().domain(), &payload.canonical_bytes());
    RootSetV2 {
        root_set_version: 1,
        owner_roots: vec![OwnerRoot {
            public_key: owner().public(),
            status: RootStatus::Active,
            not_before: None,
            not_after: None,
            since: None,
        }],
        enrolments: vec![Authorization {
            root_key_id: owner().public().id(),
            payload,
            signature,
        }],
        rotations: vec![],
        revocations: vec![],
    }
    .to_bytes()
}

struct Act {
    kind: &'static str,
    subject: Vec<(&'static str, Value)>,
    decision: Value,
    operator: &'static str,
    cell: &'static str,
}

fn act(kind: &'static str, decision: Value) -> Act {
    Act {
        kind,
        subject: vec![("repository", Value::text(repo()))],
        decision,
        operator: "rae@example.test",
        cell: CELL,
    }
}

impl Act {
    fn with(mut self, k: &'static str, v: Value) -> Act {
        self.subject.push((k, v));
        self
    }

    fn bytes(&self) -> Vec<u8> {
        self.bytes_noted("too far")
    }

    fn bytes_noted(&self, note: &str) -> Vec<u8> {
        let mut subject = Value::map();
        for (k, v) in &self.subject {
            subject = subject.with(k, v.clone()).unwrap();
        }
        encode(
            &Value::map()
                .with("v", Value::int(1).unwrap())
                .unwrap()
                .with("kind", Value::text(self.kind))
                .unwrap()
                .with("cell", Value::text(self.cell))
                .unwrap()
                .with("tenant", Value::text("t-1"))
                .unwrap()
                .with(
                    "actor",
                    Value::map()
                        .with("sub", Value::text("s-1"))
                        .unwrap()
                        .with("principal", Value::text("p-1"))
                        .unwrap()
                        .with("operator", Value::text(self.operator))
                        .unwrap(),
                )
                .unwrap()
                .with("subject", subject)
                .unwrap()
                .with("decision", self.decision.clone())
                .unwrap()
                .with("note", Value::text(note))
                .unwrap()
                .with("issued_at", Value::int((T0 + 100) as i64).unwrap())
                .unwrap()
                .with("not_after", Value::int((T0 + 120_100) as i64).unwrap())
                .unwrap(),
        )
    }
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// The relayed body of `bytes`, its record signed by `signer` at
/// `assurance`; at `passkey-bare`, a passkey record with no assertion.
fn body(bytes: &[u8], signer: &Signer, assurance: &str, expect: Json) -> Json {
    body_of((CELL, T0 + 110), bytes, signer, assurance, expect)
}

/// [`body`], for an act confirmed at a cell at a time.
fn body_of(
    (cell, verified_at): (&str, u64),
    bytes: &[u8],
    signer: &Signer,
    assurance: &str,
    expect: Json,
) -> Json {
    let act_id = Hash::of(bytes);
    let mut objects = BTreeMap::new();
    let claim = Value::map()
        .with(
            "act",
            Value::Link(Cid {
                codec: Codec::Raw,
                hash: act_id,
            }),
        )
        .unwrap()
        .with(
            "assurance",
            Value::text(assurance.strip_suffix("-bare").unwrap_or(assurance)),
        )
        .unwrap()
        .with("verified_at", Value::int(verified_at as i64).unwrap())
        .unwrap();
    let claim = if assurance == "passkey" {
        passkey::members(bytes, cell)
            .into_iter()
            .fold(claim, |c, (k, v)| c.with(k, v).unwrap())
    } else {
        claim
    };
    objects.insert(cid_of(&claim).to_string_key(), encode(&claim));
    let a = UnsignedAttestation {
        subject: act_id,
        predicate: PredicateType::new(HUMAN_ACT).unwrap(),
        issuer: Principal::new(PrincipalKind::Service, "platform"),
        claim: cid_of(&claim),
        at: at(200),
        extra: BTreeMap::new(),
    }
    .issue(signer)
    .unwrap();
    objects.insert(a.object_cid().to_string_key(), a.canonical_bytes());
    let mut fb = BTreeMap::new();
    fb.insert("attestation".into(), Value::Link(a.object_cid()));
    fb.insert("subject".into(), Value::Bytes(act_id.0.to_vec()));
    fb.insert("predicate".into(), Value::text(HUMAN_ACT));
    let fact = FactEnvelope::new("attestation.issued", 1, fb);
    objects.insert(fact.cid().to_string_key(), fact.canonical_bytes());
    let entry = UnsignedEntry::new(
        vec![EntryHash(Hash::of(b"outside the slice"))],
        signer.public().id(),
        at(201),
        fact.cid(),
        BTreeMap::new(),
    )
    .unwrap()
    .sign(signer)
    .unwrap();
    let objects: BTreeMap<String, String> =
        objects.iter().map(|(k, v)| (k.clone(), b64(v))).collect();
    json!({
        "actId": act_id.to_hex(),
        "act": b64(bytes),
        "record": {
            "attestation": a.id().0.to_hex(),
            "entry": b64(&entry.canonical_bytes()),
            "objects": objects,
        },
        "expect": expect,
    })
}

fn delivery(body: Json) -> Delivery {
    Delivery {
        delivery_id: DELIVERY.into(),
        kind: relay::KIND.into(),
        body,
        created: 1,
        expires: 2,
    }
}

struct Fake {
    calls: RefCell<Vec<Vec<String>>>,
    answer: Answered,
    /// What `run show` answers.
    show: Result<Json, Reason>,
    /// What `review show` answers.
    review: Result<Json, Reason>,
}

impl Fake {
    /// The open question holds `tool`.
    fn asking(tool: &str) -> Fake {
        Fake {
            show: Ok(json!({ "openQuestions": [
                { "id": "question-000009", "toolName": "Read" },
                { "id": "question-000001", "toolName": tool },
            ] })),
            ..Fake::ok()
        }
    }

    fn ok() -> Fake {
        Fake {
            show: Ok(
                json!({ "openQuestions": [{ "id": "question-000001", "toolName": "Write" }] }),
            ),
            review: Ok(clear()),
            calls: RefCell::new(vec![]),
            answer: Answered {
                exit: 0,
                reason: None,
                undecided: false,
            },
        }
    }
}

/// A review a judge returned with no finding, over a clean attempt.
fn clear() -> Json {
    json!({
        "tamper": "clean",
        "reviewList": [
            { "name": "acceptance", "state": "returned" },
            { "name": "spec-conformance", "state": "returned", "defaulted": false },
        ],
        "verdicts": [{ "check": "spec-conformance", "standing": "counted", "findings": [] }],
    })
}

impl Invoke for Fake {
    fn invoke(&self, argv: &[String]) -> Answered {
        self.calls.borrow_mut().push(argv.to_vec());
        self.answer.clone()
    }
}

impl Reader for Fake {
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        panic!("the relay does not read the last input")
    }

    fn report(&self, args: &[&str]) -> Result<Json, Reason> {
        match args {
            ["run", "show", "/work/alpha", _] => self.show.clone(),
            ["review", "show", "/work/alpha", "run-1" | "run-7"] => self.review.clone(),
            ["record", "events", "/work/alpha", "--limit", "1"] => Ok(json!({
                "head": { "position": 7, "recordHash": record_hash() },
            })),
            _ => panic!("{args:?}"),
        }
    }

    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        panic!("the relay reads no declaration")
    }
}

struct Host {
    _t: tempfile::TempDir,
    dir: HostDir,
    projects: Vec<Project>,
}

fn host(pinned: bool) -> Host {
    let t = tempfile::tempdir().unwrap();
    let dir = HostDir::new(t.path().join(".statecraft-host"));
    dir.ensure().unwrap();
    if pinned {
        let pin = statecraft_host::pin::Pin::parse(&pin_bytes()).unwrap();
        statecraft_host::pin::store(&dir, &pin).unwrap();
    }
    let projects = vec![Project {
        root: PathBuf::from("/work/alpha"),
        name: "alpha".into(),
        repository_id: Some(repo()),
    }];
    Host {
        _t: t,
        dir,
        projects,
    }
}

fn answer(h: &Host, fake: &Fake, d: &Delivery) -> (Outcome, Option<String>) {
    answer_with(h, fake, d, None)
}

fn answer_with(
    h: &Host,
    fake: &Fake,
    d: &Delivery,
    update: Option<HostUpdate<'_>>,
) -> (Outcome, Option<String>) {
    let cx = Context {
        dir: &h.dir,
        origin: CELL,
        projects: &h.projects,
        invoke: fake,
        reader: fake,
        update,
    };
    match relay::answer(&cx, d) {
        Reply::Known(a) => (a.outcome(), a.reason().map(str::to_string)),
        other => panic!("no answer: {other:?}"),
    }
}

fn reply(h: &Host, fake: &Fake, d: &Delivery) -> Reply {
    let cx = Context {
        dir: &h.dir,
        origin: CELL,
        projects: &h.projects,
        invoke: fake,
        reader: fake,
        update: None,
    };
    relay::answer(&cx, d)
}

/// An allow or deny of question 1 of run 1, whose subject holds `members`
/// too.
fn call(kind: &'static str, word: &str, members: &[(&'static str, Value)]) -> Act {
    let a = act(kind, Value::text(word))
        .with("run", Value::text("run-1"))
        .with("question", Value::text("question-000001"));
    members.iter().fold(a, |a, (k, v)| a.with(k, v.clone()))
}

fn record_hash() -> String {
    format!("sha256:{}", "ab".repeat(32))
}

fn input() -> String {
    "cd".repeat(32)
}

fn signed_state() -> [(&'static str, Value); 3] {
    [
        ("attempt", Value::int(1).unwrap()),
        ("call", Value::text(record_hash())),
        ("input", Value::text(input())),
    ]
}

fn allow() -> Act {
    call("call.allow", "allow-once", &signed_state())
}

fn refused(reason: &str) -> (Outcome, Option<String>) {
    (Outcome::Refused, Some(reason.to_string()))
}

#[test]
fn a_granting_act_at_idp_invokes_its_verb_with_the_relay_in_the_reason() {
    let h = host(true);
    let fake = Fake::ok();
    let bytes = allow().bytes();
    let (outcome, _) = answer(
        &h,
        &fake,
        &delivery(body(&bytes, &issuer(), "idp", json!({}))),
    );
    assert_eq!(outcome, Outcome::Ok);
    let id = Hash::of(&bytes).to_hex();
    assert_eq!(
        fake.calls.borrow()[0],
        [
            "run",
            "answer",
            "/work/alpha",
            "run-1",
            "question-000001",
            "allow",
            "rae@example.test",
            &format!("too far relayed {id} from {CELL} assurance idp"),
            "--expect-attempt",
            "1",
            "--expect-question",
            &record_hash(),
            "--expect-input",
            &input(),
        ]
    );
}

/// Spec 188 section 3.2: the three operands come from the signed subject and
/// from nowhere else, each in one form.
#[test]
fn relayed_state_an_allow_without_its_signed_state_is_refused_and_nothing_is_invoked() {
    let h = host(true);
    let fake = Fake::ok();
    let refuses = |members: &[(&'static str, Value)], reason: &str| {
        let bytes = call("call.allow", "allow-once", members).bytes();
        let expect = json!({ "attempt": "1", "call": record_hash(), "input": input() });
        let d = delivery(body(&bytes, &issuer(), "idp", expect));
        assert_eq!(answer(&h, &fake, &d), refused(reason), "{members:?}");
    };
    for gone in 0..3 {
        let mut members = signed_state().to_vec();
        members.remove(gone);
        refuses(&members, "expectation-missing");
    }
    for (at, wrong) in [
        (0, Value::text("1")),
        (0, Value::int(-1).unwrap()),
        (1, Value::text("ab".repeat(32))),
        (1, Value::text(record_hash().to_uppercase())),
        (2, Value::text(format!("sha256:{}", input()))),
        (2, Value::text("cd".repeat(31))),
        (2, Value::int(1).unwrap()),
    ] {
        let mut members = signed_state().to_vec();
        members[at].1 = wrong;
        refuses(&members, "body-invalid");
    }
    assert!(fake.calls.borrow().is_empty());
}

/// Spec 188 section 3.3: a tool the publisher would have sent as withheld is
/// not allowed from away, whatever the cell showed, and can be denied.
#[test]
fn relayed_state_a_withheld_tool_is_denied_from_away_and_never_allowed() {
    let long = "x".repeat(65);
    let edge = "x".repeat(64);
    for (tool, shown) in [
        ("Write", true),
        ("mcp__a__b", true),
        (edge.as_str(), true),
        (long.as_str(), false),
        ("a tool", false),
        ("", false),
    ] {
        let fake = Fake::asking(tool);
        let h = host(true);
        let d = delivery(body(&allow().bytes(), &issuer(), "idp", json!({})));
        let want = if shown {
            (Outcome::Ok, None)
        } else {
            refused("tool-withheld")
        };
        assert_eq!(answer(&h, &fake, &d), want, "{tool:?}");
        assert_eq!(fake.calls.borrow().len(), usize::from(shown));
        let deny = call("call.deny", "deny", &[]).bytes();
        let d = delivery(body(&deny, &issuer(), "session", json!({})));
        assert_eq!(answer(&h, &fake, &d), (Outcome::Ok, None), "{tool:?}");
    }
}

#[test]
fn relayed_state_an_allow_needs_the_open_question_to_be_read() {
    for (show, reason) in [
        (Err("verb-refused"), "question-unreadable"),
        (Ok(json!({})), "question-unreadable"),
        (
            Ok(json!({ "openQuestions": [{ "id": "question-000001" }] })),
            "question-unreadable",
        ),
        (Ok(json!({ "openQuestions": [] })), "question-not-open"),
    ] {
        let fake = Fake { show, ..Fake::ok() };
        let d = delivery(body(&allow().bytes(), &issuer(), "idp", json!({})));
        assert_eq!(answer(&host(true), &fake, &d), refused(reason));
        assert!(fake.calls.borrow().is_empty());
    }
}

/// Spec 188 section 3.4: nothing but the run and the question can stop a
/// deny, and it passes no operand.
#[test]
fn relayed_state_a_deny_needs_only_the_run_and_the_question() {
    for members in [
        vec![],
        vec![("call", Value::int(7).unwrap())],
        vec![
            ("input", Value::text("other")),
            ("attempt", Value::text("x")),
        ],
        signed_state().to_vec(),
    ] {
        let a = call("call.deny", "deny", &members);
        let (argv, _) = invoked(&a, "no", "session", json!({}));
        assert_eq!(argv[..2], ["run", "answer"]);
        assert_eq!(argv[5], "deny");
        assert_eq!(argv.len(), 8, "{argv:?}");
    }
}

/// Spec 188 section 3.5: the halt head is the signed subject's; one in the
/// relayed body, which nobody signed, supplies nothing.
#[test]
fn relayed_state_a_halt_head_in_the_body_alone_is_missing() {
    let h = host(true);
    let fake = Fake::ok();
    for (kind, word, assurance) in [
        ("repository.halt", "halt", "session"),
        ("repository.resume", "resume", "idp"),
    ] {
        for scope in ["dispatch", "all"] {
            let bytes = act(kind, scoped(word, scope)).bytes();
            let d = delivery(body(
                &bytes,
                &issuer(),
                assurance,
                json!({ "halt": "none" }),
            ));
            assert_eq!(answer(&h, &fake, &d), refused("expectation-missing"));
        }
    }
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn an_act_answered_once_is_never_invoked_again() {
    let h = host(true);
    let fake = Fake::ok();
    let d = delivery(body(&allow().bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d).0, Outcome::Ok);
    // Again under its own delivery it gets the same answer (spec 189), and
    // under another it is a replay.
    assert_eq!(answer(&h, &fake, &d).0, Outcome::Ok);
    let mut other = d.clone();
    other.delivery_id = "2d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f".into();
    assert_eq!(answer(&h, &fake, &other), refused("act-replayed"));
    assert_eq!(fake.calls.borrow().len(), 1);
}

#[test]
fn a_granting_act_needs_a_pin_and_a_record_that_verifies() {
    let fake = Fake::ok();
    let bytes = allow().bytes();
    let d = delivery(body(&bytes, &issuer(), "idp", json!({})));
    assert_eq!(
        answer(&host(false), &fake, &d),
        refused("signature-unavailable")
    );
    let stranger = Signer::from_seed(&[3; 32]);
    let d = delivery(body(&bytes, &stranger, "idp", json!({})));
    assert_eq!(answer(&host(true), &fake, &d), refused("signature-invalid"));
    // A passkey record is judged by its assertion; one that carries none
    // does not verify.
    let d = delivery(body(&bytes, &issuer(), "passkey-bare", json!({})));
    assert_eq!(answer(&host(true), &fake, &d), refused("signature-invalid"));
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn a_withdrawing_act_runs_on_its_session_record_without_a_pin() {
    let h = host(false);
    let fake = Fake::ok();
    let deny = act("call.deny", Value::text("deny"))
        .with("run", Value::text("run-1"))
        .with("question", Value::text("question-000001"));
    let bytes = deny.bytes();
    let (o, _) = answer(
        &h,
        &fake,
        &delivery(body(&bytes, &issuer(), "session", json!({}))),
    );
    assert_eq!(o, Outcome::Ok);
    let call = &fake.calls.borrow()[0];
    assert_eq!(call[5], "deny");
    assert!(call[7].ends_with(&format!(
        "relayed {} from {CELL}",
        Hash::of(&bytes).to_hex()
    )));
}

#[test]
fn an_operator_outside_the_set_is_refused_and_nothing_is_invoked() {
    let h = host(true);
    let fake = Fake::ok();
    for operator in ["rae example", "", "caf\u{e9}"] {
        let mut a = allow();
        a.operator = operator;
        let d = delivery(body(&a.bytes(), &issuer(), "idp", json!({})));
        assert_eq!(
            answer(&h, &fake, &d),
            refused("operator-invalid"),
            "{operator:?}"
        );
    }
    assert!(relay::operator_valid(&"x".repeat(254)));
    assert!(!relay::operator_valid(&"x".repeat(255)));
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn dispatch_an_unknown_kind_and_another_cell_are_refused() {
    let h = host(true);
    let fake = Fake::ok();
    let dispatch = act("run.dispatch", Value::text("dispatch")).bytes();
    let d = delivery(body(&dispatch, &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("dispatch-not-admitted"));
    let other = act("principal.suspend", Value::text("suspend")).bytes();
    let d = delivery(body(&other, &issuer(), "session", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("unknown-act"));
    let mut elsewhere = allow();
    elsewhere.cell = "https://other.example";
    let d = delivery(body(&elsewhere.bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("cell-mismatch"));
    let mut d = delivery(json!({}));
    d.kind = "statecraft/other/v1".into();
    assert_eq!(answer(&h, &fake, &d), refused("unknown-act"));
    assert_eq!(
        answer(&h, &fake, &delivery(json!({ "act": "x" }))),
        refused("body-invalid")
    );
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn a_repository_no_registered_project_or_two_map_to_is_refused() {
    let mut h = host(true);
    let fake = Fake::ok();
    let mut a = allow();
    a.subject[0] = ("repository", Value::text("22".repeat(32)));
    let d = delivery(body(&a.bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("project-unknown"));
    h.projects.push(Project {
        root: PathBuf::from("/work/beta"),
        name: "beta".into(),
        repository_id: Some(repo()),
    });
    let d = delivery(body(&allow().bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("project-unknown"));
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn land_hold_pause_stop_and_resume_need_their_expected_state() {
    let h = host(true);
    let fake = Fake::ok();
    let hold = act("review.hold", Value::text("hold")).with("run", Value::text("run-1"));
    let d = delivery(body(&hold.bytes(), &issuer(), "session", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("expectation-missing"));
    let halt = act(
        "repository.halt",
        Value::map()
            .with("value", Value::text("halt"))
            .unwrap()
            .with("scope", Value::text("all"))
            .unwrap(),
    );
    let d = delivery(body(&halt.bytes(), &issuer(), "session", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("expectation-missing"));
    assert!(fake.calls.borrow().is_empty());
}

fn scoped(value: &str, scope: &str) -> Value {
    Value::map()
        .with("value", Value::text(value))
        .unwrap()
        .with("scope", Value::text(scope))
        .unwrap()
}

/// The argument vector `act` with `note` is invoked with, after its path,
/// and the act's id.
fn invoked(act: &Act, note: &str, assurance: &str, expect: Json) -> (Vec<String>, String) {
    let h = host(true);
    let fake = Fake::ok();
    let bytes = act.bytes_noted(note);
    let d = delivery(body(&bytes, &issuer(), assurance, expect));
    assert_eq!(answer(&h, &fake, &d), (Outcome::Ok, None));
    let calls = fake.calls.borrow();
    assert_eq!(calls.len(), 1);
    (calls[0].clone(), Hash::of(&bytes).to_hex())
}

/// Section 3.6's table and rule 3: the exact vector of pause, stop and
/// resume, the halt head being the act's own. The cell's bare hex takes the
/// verb's prefix back.
#[test]
fn pause_stop_and_resume_carry_the_expected_halt_head() {
    let bare = "ab".repeat(32);
    let real = format!("sha256:{bare}");
    for (head, operand) in [("none", "none"), (bare.as_str(), real.as_str())] {
        for (kind, decision, assurance, words) in [
            (
                "repository.halt",
                scoped("halt", "dispatch"),
                "session",
                &["halt", "/work/alpha", "--scope", "dispatch"][..],
            ),
            (
                "repository.halt",
                scoped("halt", "all"),
                "session",
                &["halt", "/work/alpha"][..],
            ),
            (
                "repository.resume",
                scoped("resume", "dispatch"),
                "idp",
                &["resume", "/work/alpha", "--scope", "dispatch"][..],
            ),
            (
                "repository.resume",
                scoped("resume", "all"),
                "idp",
                &["resume", "/work/alpha"][..],
            ),
        ] {
            let a = act(kind, decision).with("halt_head", Value::text(head));
            let (argv, id) = invoked(&a, "too far", assurance, json!({}));
            let mut reason = format!("too far relayed {id} from {CELL}");
            if assurance == "idp" {
                reason.push_str(" assurance idp");
            }
            let mut want = words.to_vec();
            want.extend(["rae@example.test", &reason, "--expect-halt", operand]);
            assert_eq!(argv, want);
        }
    }
}

/// A halt head of any other form is no expectation the verb could hold.
#[test]
fn a_halt_head_of_another_form_is_refused_and_nothing_is_invoked() {
    let h = host(true);
    let fake = Fake::ok();
    for head in [
        format!("sha256:{}", "ab".repeat(32)),
        "AB".repeat(32),
        "ab".repeat(31),
        "None".into(),
        String::new(),
    ] {
        let a = act("repository.halt", scoped("halt", "all"))
            .with("halt_head", Value::text(head.clone()));
        let d = delivery(body(&a.bytes(), &issuer(), "session", json!({})));
        assert_eq!(
            answer(&h, &fake, &d),
            refused("expectation-missing"),
            "{head:?}"
        );
    }
    assert!(fake.calls.borrow().is_empty());
}

/// The members of a land's signed subject, over a review with a verdict.
fn land_members() -> Vec<(&'static str, Value)> {
    vec![
        ("run", Value::text("run-1")),
        ("attempt", Value::int(2).unwrap()),
        ("head", Value::text("12".repeat(20))),
        ("acceptance_digest", Value::text("ab".repeat(32))),
        ("verdicts", Value::text("ef".repeat(32))),
        ("decision_in_force", Value::text("cd".repeat(32))),
    ]
}

/// A land signing `members`, relayed at `assurance` beside the unsigned
/// `expect`.
fn land(members: Vec<(&'static str, Value)>, assurance: &str, expect: Json) -> Delivery {
    let land = members
        .into_iter()
        .fold(act("run.decide", Value::text("land")), |a, (k, v)| {
            a.with(k, v)
        });
    delivery(body(&land.bytes(), &issuer(), assurance, expect))
}

/// Spec 183 section 3.4: the exact vector, all five operands from the signed
/// subject whatever the unsigned `expect` holds.
#[test]
fn relayed_land_carries_all_five_signed_operands() {
    let signed = land_members()
        .into_iter()
        .fold(act("run.decide", Value::text("land")), |a, (k, v)| {
            a.with(k, v)
        });
    let expect = json!({
        "attempt": "7", "head": "00", "acceptance": "none", "verdicts": "none", "decision": "none",
    });
    for expect in [json!({}), expect] {
        let (argv, id) = invoked(&signed, "too far", "passkey", expect);
        assert_eq!(
            argv,
            [
                "review",
                "land",
                "/work/alpha",
                "run-1",
                "rae@example.test",
                &format!("too far relayed {id} from {CELL} assurance passkey"),
                "--expect-attempt",
                "2",
                "--expect-head",
                &"12".repeat(20),
                "--expect-acceptance",
                &"ab".repeat(32),
                "--expect-verdicts",
                &"ef".repeat(32),
                "--expect-decision",
                &"cd".repeat(32),
            ]
        );
    }
}

/// The platform's shared vector of a `run.decide` act, whose bytes the envelope
/// crate's `human_act` suite pins: the operands this host reads from its signed
/// subject are the ones the vector names, in its order.
#[test]
fn relayed_land_reads_the_shared_vectors_operands() {
    let vector: Json = serde_json::from_slice(include_bytes!(
        "../../statecraft-envelope/tests/vectors/run-decide-v1.json"
    ))
    .unwrap();
    let hex = vector["act"]["act_bytes"].as_str().unwrap();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let cell = vector["cell"].as_str().unwrap();
    let h = host(true);
    let fake = Fake::ok();
    let cx = Context {
        dir: &h.dir,
        origin: cell,
        projects: &h.projects,
        invoke: &fake,
        reader: &fake,
        update: None,
    };
    // The issuer verified it while it was open, at the time the act states.
    let issued_at = vector["act"]["issued_at"].as_u64().unwrap();
    let d = delivery(body_of(
        (cell, issued_at),
        &bytes,
        &issuer(),
        "passkey",
        json!({}),
    ));
    match relay::answer(&cx, &d) {
        Reply::Known(a) => assert_eq!((a.outcome(), a.reason()), (Outcome::Ok, None)),
        other => panic!("no answer: {other:?}"),
    }
    let operands: Vec<String> = vector["operands"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|pair| pair.as_array().unwrap())
        .map(|word| word.as_str().unwrap().to_string())
        .collect();
    assert_eq!(operands.len(), 10);
    let calls = fake.calls.borrow();
    assert_eq!(calls[0][..4], ["review", "land", "/work/alpha", "run-7"]);
    assert_eq!(calls[0][6..], operands);
}

/// Spec 183 section 3.4 rule 1: a member the subject lacks is never taken from
/// the body, one in another form is no member, and `none` is no verdict.
#[test]
fn relayed_land_needs_every_operand_in_its_signed_subject() {
    let fake = Fake::ok();
    let said = |members, expect| answer(&host(true), &fake, &land(members, "passkey", expect));
    let expect = json!({
        "attempt": "2",
        "head": "12".repeat(20),
        "acceptance": "ab".repeat(32),
        "acceptance_digest": "ab".repeat(32),
        "verdicts": "ef".repeat(32),
        "decision": "cd".repeat(32),
        "decision_in_force": "cd".repeat(32),
    });
    for key in [
        "attempt",
        "head",
        "acceptance_digest",
        "verdicts",
        "decision_in_force",
    ] {
        let without: Vec<_> = land_members()
            .into_iter()
            .filter(|(k, _)| *k != key)
            .collect();
        assert_eq!(
            said(without, expect.clone()),
            refused("expectation-missing"),
            "{key}"
        );
        for other in ["", "NONE", &"AB".repeat(32), "--expect-head"] {
            let mut members = land_members();
            members.iter_mut().find(|(k, _)| *k == key).unwrap().1 = Value::text(other);
            assert_eq!(
                said(members, expect.clone()),
                refused("body-invalid"),
                "{key} {other:?}"
            );
        }
    }
    let mut members = land_members();
    members.iter_mut().find(|(k, _)| *k == "head").unwrap().1 = Value::text("none");
    assert_eq!(said(members, json!({})), refused("body-invalid"));
    let mut members = land_members();
    members
        .iter_mut()
        .find(|(k, _)| *k == "verdicts")
        .unwrap()
        .1 = Value::text("none");
    assert_eq!(said(members, json!({})), refused("verdict-required"));
    assert!(fake.calls.borrow().is_empty());
}

/// Spec 183 section 3.4 rule 2, and spec 121's replay rule.
#[test]
fn relayed_land_needs_a_passkey_and_runs_once() {
    let fake = Fake::ok();
    let d = land(land_members(), "idp", json!({}));
    assert_eq!(
        answer(&host(true), &fake, &d),
        refused("assurance-insufficient")
    );
    for assurance in ["session", "passkey-bare"] {
        let d = land(land_members(), assurance, json!({}));
        let (outcome, reason) = answer(&host(true), &fake, &d);
        assert_eq!(outcome, Outcome::Refused, "{assurance}: {reason:?}");
    }
    assert!(fake.calls.borrow().is_empty());

    let h = host(true);
    let d = land(land_members(), "passkey", json!({}));
    assert_eq!(answer(&h, &fake, &d), (Outcome::Ok, None));
    assert_eq!(answer(&h, &fake, &d), refused("act-replayed"));
    assert_eq!(fake.calls.borrow().len(), 1);
}

/// Spec 183 section 3.4 rule 3: the host looks for itself, and what it cannot
/// read is not clear.
#[test]
fn relayed_land_is_refused_unless_the_host_reads_a_clear_review() {
    let edited = |pointer: &str, value: Json| {
        let mut show = clear();
        *show.pointer_mut(pointer).unwrap() = value;
        Ok(show)
    };
    let without = |key: &str| {
        let mut show = clear();
        show.as_object_mut().unwrap().remove(key);
        Ok(show)
    };
    let finding = json!([{ "id": "0123456789ab", "severity": "low", "path": "a", "line": 1, "summary": "s" }]);
    let held = json!([{ "check": "spec-conformance", "standing": "holds", "findings": finding }]);
    let unnamed = json!([{ "check": "spec-conformance", "findings": [] }]);
    for (what, review) in [
        ("finding", edited("/verdicts/0/findings", finding.clone())),
        ("held finding", edited("/verdicts", held)),
        ("no standing", edited("/verdicts", unnamed)),
        ("missing", edited("/reviewList/1/state", json!("missing"))),
        (
            "acceptance",
            edited("/reviewList/0/state", json!("missing")),
        ),
        (
            "no judge",
            edited(
                "/reviewList",
                json!([{ "name": "acceptance", "state": "returned" }]),
            ),
        ),
        ("no check", edited("/reviewList", json!([]))),
        ("found", edited("/tamper", json!("found"))),
        ("unchecked", edited("/tamper", json!("unchecked"))),
        ("no tamper", without("tamper")),
        ("no list", without("reviewList")),
        ("no verdicts", without("verdicts")),
        ("unread", Err("verb-refused")),
    ] {
        let fake = Fake {
            review,
            ..Fake::ok()
        };
        let d = land(land_members(), "passkey", json!({}));
        assert_eq!(
            answer(&host(true), &fake, &d),
            refused("review-not-clear"),
            "{what}"
        );
        assert!(fake.calls.borrow().is_empty(), "{what}");
    }
    // A finding of a verdict a later acceptance superseded is not listed.
    let superseded = json!([
        { "check": "spec-conformance", "standing": "superseded", "findings": finding },
        { "check": "spec-conformance", "standing": "counted", "findings": [] },
    ]);
    let fake = Fake {
        review: edited("/verdicts", superseded),
        ..Fake::ok()
    };
    let d = land(land_members(), "passkey", json!({}));
    assert_eq!(answer(&host(true), &fake, &d), (Outcome::Ok, None));
}

/// The verb's own refusal is passed back: a verdict recorded after the host's
/// read is its `stale-verdicts`.
#[test]
fn relayed_land_passes_the_verbs_refusal_back() {
    let fake = Fake {
        answer: Answered {
            exit: 2,
            reason: Some("stale-verdicts".into()),
            undecided: false,
        },
        ..Fake::ok()
    };
    let d = land(land_members(), "passkey", json!({}));
    assert_eq!(answer(&host(true), &fake, &d), refused("stale-verdicts"));
    assert_eq!(fake.calls.borrow().len(), 1);
}

/// The exact vector of hold: the digests pass unchanged.
#[test]
fn hold_carries_the_expected_attempt_acceptance_and_decision() {
    let digest = "ab".repeat(32);
    let other = "cd".repeat(32);
    for (acceptance, decision) in [("none", "none"), (digest.as_str(), other.as_str())] {
        let a = act("review.hold", Value::text("hold"))
            .with("run", Value::text("run-1"))
            .with("attempt", Value::int(2).unwrap())
            .with("acceptance_digest", Value::text(acceptance))
            .with("decision_in_force", Value::text(decision));
        let (argv, id) = invoked(&a, "too far", "session", json!({}));
        assert_eq!(
            argv,
            [
                "review",
                "hold",
                "/work/alpha",
                "run-1",
                "rae@example.test",
                &format!("too far relayed {id} from {CELL}"),
                "--expect-attempt",
                "2",
                "--expect-acceptance",
                acceptance,
                "--expect-decision",
                decision,
            ]
        );
    }
}

/// A hold of run 1 whose subject holds `members` beside the run.
fn hold_of(members: &[(&'static str, Value)]) -> Act {
    let hold = act("review.hold", Value::text("hold")).with("run", Value::text("run-1"));
    members
        .iter()
        .fold(hold, |a, (key, value)| a.with(key, value.clone()))
}

/// Spec 186 section 3.1: the operands are the signed subject's, each only
/// where it is there, whatever the body's unsigned `expect` holds.
#[test]
fn relayed_hold_passes_only_what_its_signed_subject_carries() {
    let digest = "ab".repeat(32);
    let attempt = ("attempt", Value::int(2).unwrap());
    let acceptance = ("acceptance_digest", Value::text(digest.as_str()));
    let decision = ("decision_in_force", Value::text("none"));
    let expect = json!({ "attempt": "7", "acceptance": "none", "decision": "cd".repeat(32) });
    let base = ["--expect-attempt", "2"];
    let a = ["--expect-acceptance", digest.as_str()];
    let d = ["--expect-decision", "none"];
    for (members, operands) in [
        (vec![attempt.clone()], base.to_vec()),
        (
            vec![attempt.clone(), acceptance.clone()],
            [base, a].concat(),
        ),
        (vec![attempt.clone(), decision.clone()], [base, d].concat()),
        (vec![attempt, acceptance, decision], [base, a, d].concat()),
    ] {
        for expect in [json!({}), expect.clone()] {
            let (argv, id) = invoked(&hold_of(&members), "too far", "session", expect);
            assert_eq!(
                argv[..5],
                ["review", "hold", "/work/alpha", "run-1", "rae@example.test"]
            );
            assert_eq!(argv[5], format!("too far relayed {id} from {CELL}"));
            assert_eq!(argv[6..], operands);
        }
    }
}

/// Spec 186 section 3.1: an attempt only the body names is no expectation,
/// and a member in another form is never read as absent.
#[test]
fn relayed_hold_without_a_signed_attempt_or_in_another_form_invokes_nothing() {
    let h = host(true);
    let fake = Fake::ok();
    let refuses = |members: &[(&'static str, Value)], reason: &'static str| {
        let expect = json!({ "attempt": "2", "acceptance": "none", "decision": "none" });
        let d = delivery(body(
            &hold_of(members).bytes(),
            &issuer(),
            "session",
            expect,
        ));
        assert_eq!(answer(&h, &fake, &d), refused(reason), "{members:?}");
    };
    let none = || Value::text("none");
    refuses(&[], "expectation-missing");
    refuses(
        &[("acceptance_digest", none()), ("decision_in_force", none())],
        "expectation-missing",
    );
    for attempt in [Value::text("2"), Value::int(-1).unwrap(), Value::map()] {
        refuses(&[("attempt", attempt)], "body-invalid");
    }
    for key in ["acceptance_digest", "decision_in_force"] {
        for value in [
            Value::int(1).unwrap(),
            Value::map(),
            Value::text(""),
            Value::text("AB".repeat(32)),
            Value::text(format!("blake3:{}", "ab".repeat(32))),
        ] {
            refuses(
                &[("attempt", Value::int(2).unwrap()), (key, value)],
                "body-invalid",
            );
        }
    }
    assert!(fake.calls.borrow().is_empty());
}

/// The verbs read an argument that begins with `--` as an option wherever it
/// stands, so a note that does is passed behind one space.
#[test]
fn a_note_that_begins_as_an_option_is_never_passed_as_one() {
    for note in ["--scope=dispatch", "--expect-halt=none", "--", "--json"] {
        let a =
            act("repository.halt", scoped("halt", "all")).with("halt_head", Value::text("none"));
        let (argv, id) = invoked(&a, note, "session", json!({}));
        assert_eq!(argv[3], format!(" {note} relayed {id} from {CELL}"));
        assert_eq!(argv[4..], ["--expect-halt", "none"]);
    }
    let a = act("repository.halt", scoped("halt", "all")).with("halt_head", Value::text("none"));
    let (argv, id) = invoked(&a, "too --far", "session", json!({}));
    assert_eq!(argv[3], format!("too --far relayed {id} from {CELL}"));
}

#[test]
fn the_verbs_refusal_is_passed_back() {
    let h = host(true);
    let fake = Fake {
        answer: Answered {
            exit: 2,
            reason: Some("question-not-open".into()),
            undecided: false,
        },
        ..Fake::ok()
    };
    let d = delivery(body(&allow().bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("question-not-open"));
    let fake = Fake {
        answer: Answered {
            exit: 4,
            reason: None,
            undecided: false,
        },
        ..Fake::ok()
    };
    let bytes = allow().bytes_noted("again");
    let d = delivery(body(&bytes, &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), (Outcome::Failed, Some("io".into())));
}

#[test]
fn a_ratification_writes_its_act_file_with_the_record_owner_only() {
    let h = host(true);
    let fake = Fake::ok();
    let ratify = act("spec.ratify", Value::text("approved"))
        .with("spec", Value::text("121-host-mode-and-hub-login"))
        .with("head", Value::text("ab".repeat(20)))
        .with("digest", Value::text("cd".repeat(32)));
    let bytes = ratify.bytes();
    let d = delivery(body(&bytes, &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d).0, Outcome::Ok);
    let call = fake.calls.borrow()[0].clone();
    assert_eq!(
        &call[..4],
        [
            "spec",
            "ratify",
            "/work/alpha",
            "121-host-mode-and-hub-login"
        ]
    );
    let file = &call[call.iter().position(|a| a == "--act").unwrap() + 1];
    assert!(file.starts_with(h.dir.root().to_str().unwrap()));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "the act file is owner-only");
    // The file is read by the parser a relayed body is read with, and its
    // record still checks under the pin.
    let (read, record) = relay::read_act_file(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(read.bytes, bytes);
    let pin = statecraft_host::pin::load(&h.dir).unwrap().unwrap();
    let checked = statecraft_envelope::human_act::check(&read, &record, pin.set()).unwrap();
    assert_eq!(checked.assurance.as_str(), "idp");
}

#[test]
fn an_act_file_round_trips_and_one_without_a_record_says_so() {
    let bytes = act("spec.ratify", Value::text("approved")).bytes();
    let carried = body(&bytes, &issuer(), "idp", json!({}));
    // The relayed body without `expect` is the file's form.
    let mut file = carried.clone();
    file.as_object_mut().unwrap().remove("expect");
    let file = serde_json::to_vec(&file).unwrap();
    let (a, r) = relay::read_act_file(&file).unwrap();
    assert_eq!(a.bytes, bytes);
    assert_eq!(
        relay::read_act_file(&relay::act_file_bytes(&a, &r)).unwrap(),
        (a.clone(), r)
    );

    let mut bare = carried.clone();
    bare.as_object_mut().unwrap().remove("expect");
    bare.as_object_mut().unwrap().remove("record");
    let bare = serde_json::to_vec(&bare).unwrap();
    assert_eq!(
        relay::read_act_file(&bare),
        Err(relay::ActFileError::NoRecord)
    );
    for bad in [
        bytes.clone(),
        b"{}".to_vec(),
        serde_json::to_vec(&carried).unwrap(),
        serde_json::to_vec(&json!({"act": "AA", "actId": "00", "record": {}})).unwrap(),
    ] {
        assert_eq!(
            relay::read_act_file(&bad),
            Err(relay::ActFileError::Invalid)
        );
    }
}

#[test]
fn an_update_approval_on_a_development_build_is_refused() {
    let h = host(true);
    let fake = Fake::ok();
    let update = Act {
        kind: "host.update",
        subject: vec![
            ("release", Value::text("ab".repeat(32))),
            ("version", Value::text("1.0.0")),
        ],
        decision: Value::text("approve"),
        operator: "rae@example.test",
        cell: CELL,
    };
    let d = delivery(body(&update.bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), refused("not-installed-from-bundle"));
    assert!(fake.calls.borrow().is_empty());
}

const HOST: &str = "0b5c3f1e-8a7d-4c2e-9f10-1234567890ab";
const OTHER_HOST: &str = "1d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f";

/// A channel offering 0.3.0 at the release revision `ab...`.
struct Offer;

impl Channel for Offer {
    fn get(&self, address: &str, _limit: u64) -> Result<Vec<u8>, ChannelError> {
        Ok(if address == update::MANIFEST_URL {
            let t = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(t.path(), b"archive").unwrap();
            serde_json::to_vec(&json!({
                "version": "0.3.0",
                "release": "ab".repeat(32),
                "archive": update::ARCHIVE_NAME,
                "sha256": update_verify::sha256_file(t.path()).unwrap(),
            }))
            .unwrap()
        } else if address.ends_with(".sig") {
            b"sig".to_vec()
        } else {
            b"archive".to_vec()
        })
    }
}

fn unpack(
    archive: &Path,
    _: &str,
    root: &Path,
) -> Result<update_verify::Verified, update_verify::Refusal> {
    let unpacked = root.join("unpack");
    let bundle = unpacked.join("Statecraft.app");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::write(bundle.join("mark"), "new").unwrap();
    Ok(update_verify::Verified {
        version: "0.3.0".into(),
        sha256: update_verify::sha256_file(archive).unwrap(),
        unpacked,
        bundle,
    })
}

struct Now;

impl statecraft_hosted::Clock for Now {
    fn now(&self) -> u64 {
        77
    }
    fn sleep(&self, _: u64) {}
}

/// One project with one run: idle, live, live with an open question, or
/// unreadable.
#[derive(Clone, Copy, PartialEq)]
enum Runs {
    Idle,
    Live,
    Asking,
    Unreadable,
}

impl Reader for Runs {
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        Err("unsupported")
    }

    fn report(&self, args: &[&str]) -> Result<Json, Reason> {
        match args[..2] {
            ["project", "list"] => Ok(json!([{ "path": "/work/alpha" }])),
            _ if *self == Runs::Unreadable => Err("verb-refused"),
            ["run", "list"] => {
                let outcome = if *self == Runs::Idle {
                    json!("accepted")
                } else {
                    Json::Null
                };
                Ok(json!({ "runs": [{ "id": "run-1",
                    "attempts": [{ "number": 1, "outcome": outcome }] }] }))
            }
            ["run", "show"] if *self == Runs::Asking => {
                Ok(json!({ "openQuestions": [{ "id": "question-000001" }] }))
            }
            ["run", "show"] => Ok(json!({ "openQuestions": [] })),
            _ => Ok(json!({})),
        }
    }

    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        Ok(None)
    }
}

fn host_update(release: &str, version: &str, hosts: Value) -> Act {
    Act {
        kind: "host.update",
        subject: vec![
            ("release", Value::text(release)),
            ("version", Value::text(version)),
            ("hosts", hosts),
        ],
        decision: Value::text("approve"),
        operator: "rae@example.test",
        cell: CELL,
    }
}

/// Answer `a` on a host installed from a bundle with 0.3.0 staged: the
/// answer, whether the worker is told to exit, and the installed mark.
fn relayed_update(a: &Act, record: &Signer, runs: Runs) -> (Outcome, Option<String>, bool, String) {
    let h = host(true);
    let installed = h.dir.root().parent().unwrap().join("Statecraft.app");
    std::fs::create_dir(&installed).unwrap();
    std::fs::write(installed.join("mark"), "old").unwrap();
    let updater = Updater {
        dir: &h.dir,
        running_version: "0.2.0",
        channel: &Offer,
        verify: &unpack,
        installed: Some(installed.clone()),
    };
    updater.check(5);
    let replaced = Cell::new(false);
    let fake = Fake::ok();
    let d = delivery(body(&a.bytes(), record, "idp", json!({})));
    let (outcome, reason) = answer_with(
        &h,
        &fake,
        &d,
        Some(HostUpdate {
            updater: &updater,
            host_id: HOST,
            reader: &runs,
            clock: &Now,
            replaced: &replaced,
        }),
    );
    assert!(fake.calls.borrow().is_empty());
    let mark = std::fs::read_to_string(installed.join("mark")).unwrap();
    (outcome, reason, replaced.get(), mark)
}

#[test]
fn a_verified_update_approval_naming_this_host_or_all_is_applied() {
    let release = "ab".repeat(32);
    for hosts in [
        Value::text("all"),
        Value::Array(vec![Value::text(OTHER_HOST), Value::text(HOST)]),
    ] {
        assert_eq!(
            relayed_update(
                &host_update(&release, "0.3.0", hosts),
                &issuer(),
                Runs::Idle
            ),
            (Outcome::Ok, None, true, "new".into())
        );
    }
}

#[test]
fn an_update_approval_is_refused_by_its_reason_and_nothing_is_swapped() {
    let release = "ab".repeat(32);
    let all = || Value::text("all");
    let good = || host_update(&release, "0.3.0", all());
    let mut declined = good();
    declined.decision = Value::text("decline");
    let mut extra = good();
    extra.subject.push(("address", Value::text("x")));
    let elsewhere = Value::Array(vec![Value::text(OTHER_HOST)]);
    for (a, signer, runs, want) in [
        (good(), owner(), Runs::Idle, "signature-invalid"),
        (declined, issuer(), Runs::Idle, "unknown-act"),
        (extra, issuer(), Runs::Idle, "body-invalid"),
        (
            host_update(&release, "0.3.0", Value::text("some")),
            issuer(),
            Runs::Idle,
            "body-invalid",
        ),
        (
            host_update(&release, "0.3.0", Value::Array(vec![])),
            issuer(),
            Runs::Idle,
            "body-invalid",
        ),
        (
            host_update(&release, "0.3.0", elsewhere),
            issuer(),
            Runs::Idle,
            "host-not-named",
        ),
        (
            host_update(&release, "0.3.1", all()),
            issuer(),
            Runs::Idle,
            "nothing-staged",
        ),
        (
            host_update(&"cd".repeat(32), "0.3.0", all()),
            issuer(),
            Runs::Idle,
            "release-mismatch",
        ),
        (good(), issuer(), Runs::Asking, "questions-open"),
        (good(), issuer(), Runs::Live, "runs-live"),
        (good(), issuer(), Runs::Unreadable, "questions-open"),
    ] {
        assert_eq!(
            relayed_update(&a, &signer, runs),
            (Outcome::Refused, Some(want.into()), false, "old".into()),
            "{want}"
        );
    }
}

/// Spec 189: a verb that queued the change, its reply and what is kept.
fn queueing() -> Fake {
    Fake {
        answer: Answered {
            exit: 0,
            reason: None,
            undecided: true,
        },
        ..Fake::ok()
    }
}

fn kept(h: &Host) -> Json {
    let path = h.dir.file(owed::FILE);
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn queued_act_has_no_answer_and_its_redelivery_runs_nothing() {
    let h = host(true);
    let fake = queueing();
    let bytes = allow().bytes_noted("a private note");
    let d = delivery(body(&bytes, &issuer(), "idp", json!({})));
    assert_eq!(reply(&h, &fake, &d), Reply::Queued);
    // No note and no operator is kept.
    assert_eq!(
        kept(&h),
        json!({ "acts": [{
            "actId": Hash::of(&bytes).to_hex(), "deliveryId": DELIVERY, "expires": 2,
            "kind": "call.allow", "origin": CELL, "assurance": "idp",
            "project": "/work/alpha", "run": "run-1", "question": "question-000001",
            "head": { "position": 7, "recordHash": record_hash() },
        }] })
    );
    assert_eq!(reply(&h, &fake, &d), Reply::Owed);
    let mut other = d.clone();
    other.delivery_id = "2d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f".into();
    assert_eq!(answer(&h, &fake, &other), refused("act-replayed"));
    assert_eq!(fake.calls.borrow().len(), 1);
}

/// An answer known at once is kept until the hub has it, a refusal before any
/// verb included, and a redelivery gets the same.
#[test]
fn queued_kinds_answered_at_once_keep_the_answer_until_it_is_taken() {
    let h = host(true);
    let fake = Fake::ok();
    let recorded = delivery(body(&allow().bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &recorded), (Outcome::Ok, None));
    assert_eq!(answer(&h, &fake, &recorded), (Outcome::Ok, None));
    let bare = call("call.allow", "allow-once", &[]).bytes();
    let mut unsigned = delivery(body(&bare, &issuer(), "idp", json!({})));
    unsigned.delivery_id = "2d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f".into();
    for _ in 0..2 {
        assert_eq!(answer(&h, &fake, &unsigned), refused("expectation-missing"));
    }
    assert_eq!(fake.calls.borrow().len(), 1);
    let ok = Acked::new(DELIVERY, Outcome::Ok, "");
    owed::taken(&h.dir, "https://other.example", [&ok]);
    assert_eq!(kept(&h)["acts"].as_array().unwrap().len(), 2);
    owed::taken(&h.dir, CELL, [&ok]);
    assert_eq!(kept(&h)["acts"].as_array().unwrap().len(), 1);
    assert_eq!(answer(&h, &fake, &recorded), refused("act-replayed"));
}

/// Section 3.4 rules 1 and 6: with no entry, no verb.
#[test]
fn queued_kinds_invoke_nothing_when_the_file_does_not_read_or_write() {
    let failed = (Outcome::Failed, Some("answered-unrecorded".to_string()));
    let fake = queueing();
    let h = host(true);
    std::fs::write(h.dir.file(owed::FILE), "{").unwrap();
    for (kind, decision, members) in [
        (
            "call.allow",
            Value::text("allow-once"),
            signed_state().to_vec(),
        ),
        ("call.deny", Value::text("deny"), vec![]),
        ("repository.halt", scoped("halt", "dispatch"), vec![]),
        ("repository.halt", scoped("halt", "all"), vec![]),
        ("repository.resume", scoped("resume", "all"), vec![]),
    ] {
        let a = act(kind, decision)
            .with("run", Value::text("run-1"))
            .with("question", Value::text("question-000001"))
            .with("halt_head", Value::text("none"));
        let a = members.iter().fold(a, |a, (k, v)| a.with(k, v.clone()));
        let assurance = match kind {
            "call.allow" | "repository.resume" => "idp",
            _ => "session",
        };
        let d = delivery(body(&a.bytes(), &issuer(), assurance, json!({})));
        assert_eq!(answer(&h, &fake, &d), failed, "{kind}");
    }
    assert!(fake.calls.borrow().is_empty());
    // A kind that never queues does not need the file.
    let hold = act("review.hold", Value::text("hold"))
        .with("run", Value::text("run-1"))
        .with("attempt", Value::int(1).unwrap())
        .with("acceptance_digest", Value::text("none"))
        .with("decision_in_force", Value::text("none"));
    let d = delivery(body(&hold.bytes(), &issuer(), "session", json!({})));
    assert_eq!(answer(&h, &Fake::ok(), &d), (Outcome::Ok, None));

    // Full: the file reads, and one entry more is over its bound.
    let h = host(true);
    let entry = json!({ "actId": "a".repeat((1 << 20) - 300), "deliveryId": "d",
        "expires": 2, "kind": "call.deny", "origin": CELL });
    let file = h.dir.file(owed::FILE);
    std::fs::write(&file, json!({ "acts": [entry] }).to_string()).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let d = delivery(body(&allow().bytes(), &issuer(), "idp", json!({})));
    assert_eq!(answer(&h, &fake, &d), failed);
    assert!(fake.calls.borrow().is_empty());
}
