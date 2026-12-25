//! Spec 172 through the built binary: `act verify <record> --policy <file>
//! --reason <reason>` for an owner act (sections 3.3 to 3.5 and 3.7; R-2,
//! R-3, R-5, I-1).
//!
//! The acts and records are assembled from the envelope crate's own
//! constructors, the assertions by a P-256 key made for this process. The
//! records are signed by an issuer no policy here names, because an owner act
//! is decided by the pinned credential alone.

#![cfg(unix)]

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/human_act_fixture.rs"]
mod human_act_fixture;

use base64::Engine;
use human_act_fixture::{CELL, T0, act_file_with, passkey, repo, stranger};
use serde_json::{Value, json};
use statecraft_envelope::cbor::encode;
use statecraft_envelope::value::Value as Cbor;
use std::process::Command;

const SPEC: &str = "300-a-spec";

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn d(byte: &str) -> String {
    byte.repeat(32)
}

fn tree(byte: &str) -> String {
    byte.repeat(20)
}

fn map(members: &[(&str, Cbor)]) -> Cbor {
    members
        .iter()
        .fold(Cbor::map(), |m, (k, v)| m.with(k, v.clone()).unwrap())
}

fn t(s: impl Into<String>) -> Cbor {
    Cbor::text(s.into())
}

fn oid(byte: &str) -> Cbor {
    map(&[("format", t("sha1")), ("oid", t(tree(byte)))])
}

/// An act's changeable parts.
#[derive(Clone)]
struct Act {
    kind: &'static str,
    decision: Cbor,
    cell: &'static str,
    sub: &'static str,
    subject: Vec<(&'static str, Cbor)>,
}

impl Act {
    fn new(kind: &'static str, decision: &str, subject: &[(&'static str, Cbor)]) -> Act {
        let mut members = vec![("repository", t(repo()))];
        members.extend_from_slice(subject);
        Act {
            kind,
            decision: t(decision),
            cell: CELL,
            sub: "s-1",
            subject: members,
        }
    }

    /// This act with the subject member `k` set to `v`.
    fn with(&self, k: &'static str, v: Cbor) -> Act {
        let mut act = self.clone();
        act.subject.retain(|(n, _)| *n != k);
        act.subject.push((k, v));
        act
    }

    fn without(&self, k: &str) -> Act {
        let mut act = self.clone();
        act.subject.retain(|(n, _)| *n != k);
        act
    }

    fn bytes(&self) -> Vec<u8> {
        encode(&map(&[
            ("v", Cbor::int(1).unwrap()),
            ("kind", t(self.kind)),
            ("cell", t(self.cell)),
            ("tenant", t("t-1")),
            (
                "actor",
                map(&[
                    ("sub", t(self.sub)),
                    ("principal", t("p-1")),
                    ("operator", t("rae@example.test")),
                ]),
            ),
            ("subject", map(&self.subject)),
            ("decision", self.decision.clone()),
            ("issued_at", Cbor::int((T0 + 100) as i64).unwrap()),
            ("not_after", Cbor::int((T0 + 120_100) as i64).unwrap()),
        ]))
    }

    /// The record of this act, confirmed by the process's passkey.
    fn record(&self) -> Value {
        let bytes = self.bytes();
        let members = passkey::members(&bytes, self.cell).to_vec();
        act_file_with(&bytes, &stranger(), "passkey", members)
    }
}

fn ratify() -> Act {
    let digest = map(&[
        ("construction", t("file-bytes-sha256")),
        ("value", t(d("aa"))),
    ]);
    Act::new(
        "spec.ratify",
        "approved",
        &[
            ("spec", t(SPEC)),
            ("head", t(tree("0c"))),
            ("digest", digest),
        ],
    )
}

fn complete() -> Act {
    Act::new(
        "spec.complete",
        "complete",
        &[
            ("spec", t(SPEC)),
            ("digest", t(d("aa"))),
            ("verification", t(d("bb"))),
        ],
    )
}

fn authority() -> Act {
    Act::new("repository.authority", "accept", &[("tree", oid("1a"))])
}

fn exception() -> Act {
    Act::new(
        "review.exception",
        "accept",
        &[
            ("tree", oid("1a")),
            (
                "content",
                map(&[("base", t("main")), ("digest", t(d("cc")))]),
            ),
            ("verdict", t(d("dd"))),
            ("findings", t(d("ee"))),
        ],
    )
}

/// The operands a gate computes for each reason, for the acts above.
fn operands(reason: &str) -> Vec<String> {
    let mut out = vec![format!("--reason={reason}")];
    match reason {
        "ratification" | "completion" => {
            out.push(format!("--spec={SPEC}"));
            out.push(format!("--digest={}", d("aa")));
        }
        "authority-change" => out.push(format!("--tree=sha1:{}", tree("1a"))),
        _ => {
            out.push(format!("--tree=sha1:{}", tree("1a")));
            out.push("--base=main".into());
            out.push(format!("--content={}", d("cc")));
            out.push(format!("--verdict={}", d("dd")));
            out.push(format!("--findings={}", d("ee")));
        }
    }
    out
}

/// `list` with the operand `name` set to `value`.
fn set(mut list: Vec<String>, name: &str, value: &str) -> Vec<String> {
    let flag = format!("--{name}=");
    let at = list.iter().position(|a| a.starts_with(&flag)).unwrap();
    list[at] = format!("{flag}{value}");
    list
}

/// The credential id and COSE key the process's passkey carries.
fn credential() -> (Vec<u8>, Vec<u8>) {
    let members = passkey::members(b"any", CELL);
    let m = members[1].1.as_map().unwrap();
    match (&m["id"], &m["cose_key"]) {
        (Cbor::Bytes(id), Cbor::Bytes(key)) => (id.clone(), key.clone()),
        other => panic!("{other:?}"),
    }
}

/// A policy's `cellActs`, pinning the process's passkey and one other
/// credential of the same owner.
fn cell_acts() -> Value {
    let (id, key) = credential();
    let entry = |id: &[u8]| json!({"owner": "s-1", "id": b64(id), "alg": -7, "key": b64(&key)});
    json!({
        "cell": CELL,
        "repository": repo(),
        "verifier": "0.4.0",
        "credentials": [entry(&id), entry(b"another")],
    })
}

struct Run {
    code: i32,
    answer: Value,
}

/// `act verify` over `record` and `cell_acts`, in a directory holding only
/// the two files.
fn verify_under(record: &Value, cell_acts: &Value, operands: &[String]) -> Run {
    let policy = json!({"parameters": {"cellActs": cell_acts}});
    verify_files(
        &serde_json::to_vec(record).unwrap(),
        &serde_json::to_vec(&policy).unwrap(),
        operands,
    )
}

fn verify_files(record: &[u8], policy: &[u8], operands: &[String]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("record.json"), record).unwrap();
    std::fs::write(dir.path().join("policy.json"), policy).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_statecraft-cli"))
        .args(["act", "verify", "record.json", "--json"])
        .args(["--policy", "policy.json"])
        .args(operands)
        .current_dir(dir.path())
        .env_clear()
        .env("HOME", dir.path())
        .output()
        .unwrap();
    let mut held: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    held.sort();
    assert_eq!(
        held,
        ["policy.json", "record.json"],
        "the verb writes nothing"
    );
    let answer = json_naming::from_output(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    let code = out.status.code().unwrap();
    assert_eq!(answer["verb"], "act.verify");
    Run {
        code,
        // A refusal's words are the envelope's.
        answer: if code < 2 {
            json_naming::payload(&answer).clone()
        } else {
            answer
        },
    }
}

fn verify(act: &Act, reason: &str) -> Run {
    verify_under(&act.record(), &cell_acts(), &operands(reason))
}

/// Not admitted: exit 1, and the check that failed.
fn fails(run: &Run, check: &str, case: &str) {
    assert_eq!(run.code, 1, "{case}: {}", run.answer);
    assert_eq!(run.answer["outcome"], "not-admitted", "{case}");
    assert_eq!(run.answer["check"], check, "{case}: {}", run.answer);
}

fn rows() -> [(&'static str, Act); 4] {
    [
        ("ratification", ratify()),
        ("completion", complete()),
        ("authority-change", authority()),
        ("unanswered-findings", exception()),
    ]
}

#[test]
fn a_passkey_act_admits_the_reason_it_was_taken_for_and_no_other() {
    for (reason, act) in rows() {
        let run = verify(&act, reason);
        assert_eq!(run.code, 0, "{reason}: {}", run.answer);
        assert_eq!(run.answer["outcome"], "admitted");
        assert_eq!(run.answer["reason"], reason);
        assert_eq!(run.answer["act"], act.record()["actId"]);
        assert_eq!(run.answer["credential"], hex_of(&credential().0).as_str());
        assert_eq!(run.answer["carried"], false);
        // The gate checks a ratification's commit against the base branch.
        let head = if reason == "ratification" {
            json!(tree("0c"))
        } else {
            Value::Null
        };
        assert_eq!(run.answer["head"], head);
        for (other, _) in rows() {
            if other != reason {
                fails(&verify(&act, other), "act-not-binding", other);
            }
        }
    }
}

fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn each_member_the_gate_computes_is_compared() {
    let digest = |construction: &str, value: String| {
        map(&[("construction", t(construction)), ("value", t(value))])
    };
    let content = |base: &str, value: String| map(&[("base", t(base)), ("digest", t(value))]);
    let moved = exception().with("tree", oid("2b"));
    let cases: Vec<(&str, &str, Act)> = vec![
        (
            "ratification",
            "repository",
            ratify().with("repository", t(d("22"))),
        ),
        (
            "ratification",
            "spec",
            ratify().with("spec", t("301-another")),
        ),
        (
            "ratification",
            "digest",
            ratify().with("digest", digest("file-bytes-sha256", d("ab"))),
        ),
        (
            "ratification",
            "construction",
            ratify().with("digest", digest("sha256", d("aa"))),
        ),
        ("ratification", "head", ratify().with("head", t("main"))),
        ("ratification", "extra", ratify().with("extra", t("x"))),
        (
            "completion",
            "repository",
            complete().with("repository", t(d("22"))),
        ),
        (
            "completion",
            "spec",
            complete().with("spec", t("301-another")),
        ),
        (
            "completion",
            "digest",
            complete().with("digest", t(d("ab"))),
        ),
        (
            "completion",
            "no verification",
            complete().without("verification"),
        ),
        (
            "completion",
            "null verification",
            complete().with("verification", Cbor::Null),
        ),
        (
            "authority-change",
            "repository",
            authority().with("repository", t(d("22"))),
        ),
        (
            "authority-change",
            "tree",
            authority().with("tree", oid("2b")),
        ),
        (
            "authority-change",
            "tree without its format",
            authority().with("tree", t(tree("1a"))),
        ),
        (
            "authority-change",
            "format",
            authority().with(
                "tree",
                map(&[("format", t("sha256")), ("oid", t(tree("1a")))]),
            ),
        ),
        (
            "unanswered-findings",
            "repository",
            exception().with("repository", t(d("22"))),
        ),
        (
            "unanswered-findings",
            "verdict",
            exception().with("verdict", t(d("ab"))),
        ),
        (
            "unanswered-findings",
            "findings",
            exception().with("findings", t(d("ab"))),
        ),
        (
            "unanswered-findings",
            "moved with other findings",
            moved.with("findings", t(d("ab"))),
        ),
        (
            "unanswered-findings",
            "moved with other content",
            moved.with("content", content("main", d("ab"))),
        ),
        (
            "unanswered-findings",
            "moved to another base",
            moved.with("content", content("release", d("cc"))),
        ),
    ];
    for (reason, case, act) in cases {
        fails(
            &verify(&act, reason),
            "act-not-binding",
            &format!("{reason}: {case}"),
        );
    }
    for (reason, act) in rows() {
        let mut other = act.clone();
        other.decision = t("refuse");
        fails(&verify(&other, reason), "act-not-binding", "decision");
    }
}

#[test]
fn an_exception_is_carried_to_a_moved_tree_and_an_authority_act_is_not() {
    let moved = format!("sha1:{}", tree("2b"));
    // A re-review writes another verdict record; the findings are the same.
    let ops = set(operands("unanswered-findings"), "tree", &moved);
    let ops = set(ops, "verdict", &d("d1"));
    let run = verify_under(&exception().record(), &cell_acts(), &ops);
    assert_eq!(run.code, 0, "{}", run.answer);
    assert_eq!(run.answer["carried"], true);

    let ops = set(operands("authority-change"), "tree", &moved);
    let run = verify_under(&authority().record(), &cell_acts(), &ops);
    fails(&run, "act-not-binding", "a moved authority change");
}

#[test]
fn only_a_verified_passkey_assertion_under_a_pinned_credential_admits() {
    let ops = operands("authority-change");
    let act = authority();
    let bytes = act.bytes();
    let good = passkey::members(&bytes, CELL).to_vec();
    let under = |assurance: &str, members: Vec<(&'static str, Cbor)>| {
        let record = act_file_with(&bytes, &stranger(), assurance, members);
        verify_under(&record, &cell_acts(), &ops)
    };
    assert_eq!(under("passkey", good.clone()).code, 0);

    // No assurance but passkey, whatever members come with it.
    for assurance in ["idp", "session"] {
        fails(
            &under(assurance, good.clone()),
            "assertion-required",
            assurance,
        );
    }
    fails(
        &under("delegate", good.clone()),
        "delegation-not-admitted",
        "delegate",
    );
    fails(
        &under("passkey", vec![]),
        "signature-invalid",
        "no assertion",
    );
    // Presence without verification, and verification without presence.
    for flags in [0x01, 0x04] {
        let members = passkey::members_flagged(&bytes, CELL, flags).to_vec();
        fails(&under("passkey", members), "user-not-verified", "flags");
    }
    // The assertion of another act, and of another cell.
    let other = passkey::members(&complete().bytes(), CELL).to_vec();
    fails(
        &under("passkey", other),
        "client-data-mismatch",
        "another act",
    );
    let elsewhere = passkey::members(&bytes, "https://other.example").to_vec();
    fails(
        &under("passkey", elsewhere),
        "client-data-mismatch",
        "another origin",
    );
    // A signature that does not verify.
    let mut assertion = good[0].1.as_map().unwrap().clone();
    let Some(Cbor::Bytes(signature)) = assertion.get_mut("signature") else {
        panic!("a signature");
    };
    *signature.last_mut().unwrap() ^= 1;
    let forged = vec![("assertion", Cbor::Map(assertion)), good[1].clone()];
    fails(&under("passkey", forged), "signature-invalid", "signature");
}

#[test]
fn the_cell_the_owner_and_the_key_are_the_pinned_ones() {
    let ops = operands("authority-change");
    // An act whole and well signed at another cell.
    let mut elsewhere = authority();
    elsewhere.cell = "https://other.example";
    fails(
        &verify_under(&elsewhere.record(), &cell_acts(), &ops),
        "client-data-mismatch",
        "another cell",
    );
    // An act by a person the credential is not pinned to.
    let mut other = authority();
    other.sub = "s-2";
    fails(
        &verify_under(&other.record(), &cell_acts(), &ops),
        "credential-unknown",
        "another owner",
    );
    let (id, key) = credential();
    // The credential is not pinned.
    let mut pins = cell_acts();
    pins["credentials"][0]["id"] = json!(b64(b"a third"));
    let record = authority().record();
    fails(
        &verify_under(&record, &pins, &ops),
        "credential-unknown",
        "unpinned",
    );
    // The policy pins another key for that id, so the carried one is refused.
    let mut pins = cell_acts();
    let mut changed = key;
    *changed.last_mut().unwrap() ^= 1;
    pins["credentials"][0]["key"] = json!(b64(&changed));
    assert_eq!(pins["credentials"][0]["id"], json!(b64(&id)));
    fails(
        &verify_under(&record, &pins, &ops),
        "credential-unknown",
        "another key",
    );
}

#[test]
fn a_record_that_does_not_read_admits_nothing() {
    let policy = serde_json::to_vec(&json!({"parameters": {"cellActs": cell_acts()}})).unwrap();
    let ops = operands("authority-change");
    let run = verify_files(b"not json", &policy, &ops);
    fails(&run, "signature-invalid", "not json");
    assert_eq!(run.answer["act"], Value::Null);

    let mut bare = authority().record();
    bare.as_object_mut().unwrap().remove("record");
    fails(
        &verify_under(&bare, &cell_acts(), &ops),
        "signature-unavailable",
        "no record",
    );
    // The record of another act.
    let mut swapped = authority().record();
    swapped["record"] = complete().record()["record"].clone();
    fails(
        &verify_under(&swapped, &cell_acts(), &ops),
        "signature-invalid",
        "another act's record",
    );
}

/// A change to a `cellActs` object.
type Edit = Box<dyn Fn(&mut Value)>;

#[test]
fn a_policy_that_pins_nothing_readable_is_refused() {
    let record = serde_json::to_vec(&authority().record()).unwrap();
    let ops = operands("authority-change");
    for policy in ["{}", r#"{"parameters":{}}"#, "nonsense"] {
        let run = verify_files(&record, policy.as_bytes(), &ops);
        assert_eq!(run.code, 2, "{policy}: {}", run.answer);
    }
    let put = |at: &'static str, v: Value| -> Edit {
        Box::new(move |c: &mut Value| {
            *c.pointer_mut(at).unwrap() = v.clone();
        })
    };
    let add =
        |k: &'static str, v: Value| -> Edit { Box::new(move |c: &mut Value| c[k] = v.clone()) };
    let root = format!("sha256:{}", d("ab"));
    let edits: Vec<(&str, Edit)> = vec![
        (
            "a cell with a path",
            put("/cell", json!("https://cell.example/x")),
        ),
        ("a short repository", put("/repository", json!("11"))),
        ("a version range", put("/verifier", json!("^0.4"))),
        ("no credentials", put("/credentials", json!([]))),
        (
            "an owner named once",
            put("/credentials/1/owner", json!("s-2")),
        ),
        (
            "a repeated id",
            put("/credentials/1/id", json!(b64(&credential().0))),
        ),
        ("another algorithm", put("/credentials/0/alg", json!(-8))),
        (
            "an unknown algorithm",
            put("/credentials/0/alg", json!(-36)),
        ),
        ("a padded id", put("/credentials/0/id", json!("YQ=="))),
        (
            "a key that is no key",
            put("/credentials/0/key", json!("AAAA")),
        ),
        ("an unknown member", add("extra", json!(1))),
        ("a bare root set", add("rootSet", json!(d("ab")))),
        ("delegated alone", add("delegated", json!(true))),
        (
            "delegated false",
            Box::new(move |c| {
                c["rootSet"] = json!(root);
                c["delegated"] = json!(false);
            }),
        ),
    ];
    for (case, edit) in edits {
        let mut pins = cell_acts();
        edit(&mut pins);
        let run = verify_under(&authority().record(), &pins, &ops);
        assert_eq!(run.code, 2, "{case}: {}", run.answer);
    }
    // Seventeen credentials.
    let mut pins = cell_acts();
    let entry = pins["credentials"][0].clone();
    let many: Vec<Value> = (0..17u8)
        .map(|n| {
            let mut e = entry.clone();
            e["id"] = json!(b64(&[n, 1]));
            e
        })
        .collect();
    pins["credentials"] = json!(many);
    assert_eq!(verify_under(&authority().record(), &pins, &ops).code, 2);
}

#[test]
fn a_policy_that_declares_delegated_still_admits_no_delegated_act() {
    let mut pins = cell_acts();
    pins["rootSet"] = json!(format!("sha256:{}", d("ab")));
    pins["delegated"] = json!(true);
    let act = complete();
    let ops = operands("completion");
    assert_eq!(verify_under(&act.record(), &pins, &ops).code, 0);
    let bytes = act.bytes();
    let record = act_file_with(&bytes, &stranger(), "delegate", vec![]);
    fails(
        &verify_under(&record, &pins, &ops),
        "delegation-not-admitted",
        "declared",
    );
}

#[test]
fn operands_that_name_no_question_are_a_usage_error() {
    let record = authority().record();
    let base = operands("authority-change");
    let cases: Vec<(&str, Vec<String>)> = vec![
        ("no reason", vec![]),
        ("an unknown reason", vec!["--reason=skipped-review".into()]),
        ("no tree", vec!["--reason=authority-change".into()]),
        (
            "a tree without its format",
            set(base.clone(), "tree", &tree("1a")),
        ),
        (
            "an operand of another reason",
            [base, vec!["--spec=300-a-spec".into()]].concat(),
        ),
        (
            "a prefixed digest",
            set(
                operands("completion"),
                "digest",
                &format!("sha256:{}", d("aa")),
            ),
        ),
    ];
    for (case, ops) in cases {
        let run = verify_under(&record, &cell_acts(), &ops);
        assert_eq!(run.code, 3, "{case}: {}", run.answer);
    }
}
