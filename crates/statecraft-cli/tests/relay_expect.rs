//! Spec 121 section 3.6 rule 3 through the built binary: the argument vector
//! the host's relay builds is run as it stands against a fixture home, and
//! the expected state it carries is read back through the worker's own host
//! state (section 3.5) or `review show`. Acts and records are assembled from
//! public, test-only seeds (`support/human_act_fixture.rs`).

#![cfg(unix)]

#[path = "support/hermetic_git.rs"]
mod hermetic_git;

#[path = "support/human_act_fixture.rs"]
mod human_act_fixture;

#[path = "support/json_naming.rs"]
mod json_naming;

#[path = "support/provider_token.rs"]
mod provider_token;

#[path = "support/review_fixture.rs"]
mod review_fixture;

use human_act_fixture::{CELL, T0, act_file, declaration, issuer, pin, repo};
use review_fixture::{Fixture, RUN, no_findings, policy, two_findings};
use serde_json::{Value, json};
use statecraft_envelope::cbor::encode;
use statecraft_envelope::value::Value as Cbor;
use statecraft_host::dir::HostDir;
use statecraft_host::owed;
use statecraft_host::relay::{self, Answered, Context, Invoke, Reply};
use statecraft_host::state::{self, Facts, Reader, Reason};
use statecraft_hosted::hub::{Delivery, Outcome};
use statecraft_run::question::{self, HeldCall, Raise, State};
use std::path::Path;

/// The worker's two seams, both the built binary in the fixture's home.
struct Host<'a>(&'a Fixture);

impl Host<'_> {
    fn envelope(&self, args: &[&str]) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        let out = self.0.cli(&args);
        json_naming::from_output(&out.stdout)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {}", String::from_utf8_lossy(&out.stdout)))
    }

    /// This project's halt entry as the heartbeat carries it.
    fn halt(&self) -> Value {
        self.state()["halt"][0].clone()
    }

    fn state(&self) -> Value {
        let facts = Facts {
            label: "h",
            version: "0",
            heartbeat_secs: 15,
            applied_generation: None,
            acked: &[],
            update: json!("none"),
            unapplied: json!([]),
            last_input_at: Value::Null,
            push_mode: Value::Null,
        };
        state::host_state(self, CELL, &facts)
    }

    /// Relay one act and answer what the cell would be told.
    fn relay(
        &self,
        kind: &str,
        subject: &[(&str, Cbor)],
        decision: Cbor,
        note: &str,
    ) -> (Outcome, Option<String>) {
        match self.reply(kind, subject, decision, note) {
            Reply::Known(answer) => (answer.outcome(), answer.reason().map(str::to_string)),
            other => panic!("no answer: {other:?}"),
        }
    }

    fn dir(&self) -> HostDir {
        HostDir::new(self.0.operator_home.path().join(".statecraft-host"))
    }

    /// The same, or that no answer is known yet. The delivery's id is the
    /// note, and it expires at second 10.
    fn reply(&self, kind: &str, subject: &[(&str, Cbor)], decision: Cbor, note: &str) -> Reply {
        let home = self.0.operator_home.path();
        pin(home);
        let bytes = act(kind, subject, decision, note);
        let grants = matches!(kind, "run.decide" | "repository.resume" | "call.allow");
        let assurance = match kind {
            "run.decide" => "passkey",
            _ if grants => "idp",
            _ => "session",
        };
        let mut body = act_file(&bytes, &issuer(), assurance);
        body["expect"] = json!({});
        let projects = state::projects(self, CELL).unwrap();
        relay::answer(
            &Context {
                dir: &self.dir(),
                origin: CELL,
                projects: &projects,
                invoke: self,
                reader: self,
                update: None,
            },
            &Delivery {
                delivery_id: note.into(),
                kind: relay::KIND.into(),
                body,
                created: 1,
                expires: 10_000,
            },
        )
    }

    /// What a heartbeat at `now` would say of the acts owed, by note.
    fn look(&self, now: u64) -> Vec<(String, Outcome, Option<String>)> {
        owed::look(&self.dir(), self, CELL, now, || false)
            .iter()
            .map(|a| {
                let reason = a.reason().map(str::to_string);
                (a.delivery_id().to_string(), a.outcome(), reason)
            })
            .collect()
    }

    fn halts(&self, verb: &str, scope: &str, head: &str, note: &str) -> (Outcome, Option<String>) {
        let decision = Cbor::map()
            .with("value", Cbor::text(verb))
            .unwrap()
            .with("scope", Cbor::text(scope))
            .unwrap();
        self.relay(
            &format!("repository.{verb}"),
            &[("halt_head", Cbor::text(head))],
            decision,
            note,
        )
    }

    fn decides(
        &self,
        kind: &str,
        word: &str,
        acceptance: &str,
        decision: &str,
    ) -> (Outcome, Option<String>) {
        self.relay(
            kind,
            &[
                ("run", Cbor::text(RUN)),
                ("attempt", Cbor::int(1).unwrap()),
                ("acceptance_digest", Cbor::text(acceptance)),
                ("decision_in_force", Cbor::text(decision)),
            ],
            Cbor::text(word),
            "seen",
        )
    }
}

impl Reader for Host<'_> {
    fn idle(&self) -> Result<std::time::Duration, Reason> {
        Err("unsupported")
    }

    fn report(&self, args: &[&str]) -> Result<Value, Reason> {
        let v = self.envelope(args);
        match v["exitCode"].as_i64() {
            Some(0 | 1) => Ok(v["report"].clone()),
            _ => Err("verb-refused"),
        }
    }

    fn declaration(&self, _: &Path) -> Result<Option<Vec<u8>>, Reason> {
        Ok(Some(declaration().into_bytes()))
    }
}

impl Invoke for Host<'_> {
    fn invoke(&self, argv: &[String]) -> Answered {
        let v = self.envelope(&argv.iter().map(String::as_str).collect::<Vec<_>>());
        let error = &v["error"];
        Answered {
            exit: v["exitCode"].as_i64().unwrap() as i32,
            reason: error["details"]["reason"]
                .as_str()
                .or(error["kind"].as_str())
                .map(str::to_string),
            undecided: v["report"]
                .get("queued")
                .is_some_and(|q| q != &json!(false)),
        }
    }
}

fn act(kind: &str, subject: &[(&str, Cbor)], decision: Cbor, note: &str) -> Vec<u8> {
    let map = |members: &[(&str, Cbor)]| {
        members
            .iter()
            .fold(Cbor::map(), |m, (k, v)| m.with(k, v.clone()).unwrap())
    };
    let mut named = vec![("repository", Cbor::text(repo()))];
    named.extend(subject.iter().cloned());
    encode(&map(&[
        ("v", Cbor::int(1).unwrap()),
        ("kind", Cbor::text(kind)),
        ("cell", Cbor::text(CELL)),
        ("tenant", Cbor::text("t-1")),
        (
            "actor",
            map(&[
                ("sub", Cbor::text("s-1")),
                ("principal", Cbor::text("p-1")),
                ("operator", Cbor::text("rae@example.test")),
            ]),
        ),
        ("subject", map(&named)),
        ("decision", decision),
        ("note", Cbor::text(note)),
        ("issued_at", Cbor::int((T0 + 100) as i64).unwrap()),
        ("not_after", Cbor::int((T0 + 120_100) as i64).unwrap()),
    ]))
}

const OK: (Outcome, Option<String>) = (Outcome::Ok, None);

fn refused(reason: &str) -> (Outcome, Option<String>) {
    (Outcome::Refused, Some(reason.into()))
}

/// Pause expecting `none`, read the head the worker reports, stop and resume
/// expecting it; a head since replaced is the verb's `stale-halt` and
/// appends nothing.
#[test]
fn a_relayed_halt_and_resume_join_at_the_head_the_worker_reports() {
    let f = Fixture::new(None);
    let host = Host(&f);
    assert_eq!(host.halt()["head"], "none");
    assert_eq!(host.halt()["scopes"], json!([]));

    assert_eq!(host.halts("halt", "dispatch", "none", "one"), OK);
    let halt = host.halt();
    assert_eq!(halt["scopes"], json!(["dispatch"]));
    let first = halt["head"].as_str().unwrap().to_string();
    assert!(
        first.len() == 64 && !first.contains(':'),
        "the cell's reader takes only bare hex: {first}"
    );

    assert_eq!(host.halts("halt", "all", &first, "two"), OK);
    let second = host.halt()["head"].as_str().unwrap().to_string();
    assert_eq!(host.halt()["scopes"].as_array().unwrap().len(), 3);

    let before = f.records();
    for stale in [first.as_str(), "none"] {
        assert_eq!(
            host.halts("resume", "all", stale, "late"),
            refused("stale-halt")
        );
        assert_eq!(
            host.halts("halt", "dispatch", stale, "late"),
            refused("stale-halt")
        );
    }
    assert_eq!(f.records(), before, "a stale expectation appends nothing");
    assert_eq!(host.halt()["head"], second.as_str());

    assert_eq!(host.halts("resume", "all", &second, "three"), OK);
    assert_eq!(host.halt()["scopes"], json!([]));
    assert_eq!(f.records(), before + 1);
}

/// A note that begins as an option neither narrows the halt nor stops it.
#[test]
fn a_note_that_begins_as_an_option_still_halts_every_scope() {
    let f = Fixture::new(None);
    let host = Host(&f);
    let mut head = "none".to_string();
    for note in ["--scope=dispatch", "--expect-halt=none", "--json"] {
        assert_eq!(host.halts("halt", "all", &head, note), OK, "{note}");
        let halt = host.halt();
        assert_eq!(halt["scopes"].as_array().unwrap().len(), 3, "{note}");
        head = halt["head"].as_str().unwrap().to_string();
        let list = host.report(&["run", "list", &f.root()]).unwrap();
        let reason = list["halt"]["halted"][0]["reason"].as_str().unwrap();
        assert!(reason.trim_start().starts_with(note), "{reason}");
    }
}

/// An accepted attempt whose tamper answer is clean and whose one judge
/// returned `verdict`.
fn judged(verdict: statecraft_review::verdict::Verdict) -> Fixture {
    let f = Fixture::accepted(Some(policy()));
    tamper(&f, "none-observed");
    f.verdict("spec-conformance", verdict);
    f
}

/// Record the latest attempt's tamper answers again, `answer` for a write.
fn tamper(f: &Fixture, answer: &str) {
    let mut chain = f.chain();
    let mut entry = chain
        .entries()
        .into_iter()
        .rfind(|e| e.subject == statecraft_run::session::ACCOUNTING_SUBJECT)
        .unwrap();
    entry.detail["tamperFindings"] = json!([]);
    entry.detail["tamperAnswers"] =
        json!({ "writeRequest": answer, "recordChange": "none-observed" });
    chain
        .append(&format!("tamper-{answer}"), "2026-12-25T00:00:00Z", &entry)
        .unwrap();
}

/// This project's one review entry as the heartbeat carries it: what a card
/// shows, and what the person signs.
fn card(host: &Host<'_>) -> Value {
    let reviews = host.state()["reviews"].clone();
    assert_eq!(reviews.as_array().map(Vec::len), Some(1), "{reviews}");
    reviews[0].clone()
}

/// Land what `card` shows, one member of the subject replaced where `with`
/// names it.
fn lands(
    host: &Host<'_>,
    card: &Value,
    with: (&str, &str),
    note: &str,
) -> (Outcome, Option<String>) {
    let digest = |v: &Value| v["digest"].as_str().or(v.as_str()).unwrap().to_string();
    let subject: Vec<(&str, Cbor)> = [
        ("run", card["run"].as_str().unwrap().to_string()),
        (
            "head",
            card["candidate"]["head"].as_str().unwrap().to_string(),
        ),
        ("acceptance_digest", digest(&card["acceptance"])),
        ("verdicts", digest(&card["verdictsDigest"])),
        ("decision_in_force", digest(&card["decision"])),
    ]
    .into_iter()
    .map(|(k, v)| {
        (
            k,
            Cbor::text(if k == with.0 { with.1.to_string() } else { v }),
        )
    })
    .chain([(
        "attempt",
        Cbor::int(card["attempt"].as_i64().unwrap()).unwrap(),
    )])
    .collect();
    host.relay("run.decide", &subject, Cbor::text("land"), note)
}

/// Spec 183 sections 3.3, 3.4 and 3.6: a land signed over what the heartbeat
/// carries is recorded, and names its act and the passkey.
#[test]
fn relayed_land_is_recorded_over_the_review_the_heartbeat_showed() {
    let f = judged(no_findings());
    let host = Host(&f);
    let shown = card(&host);
    let show = f.show().1;
    assert_eq!(shown["run"], RUN);
    assert_eq!(shown["attempt"], 1);
    assert_eq!(shown["next"], show["next"]);
    assert_eq!(
        shown["acceptance"],
        json!({
            "id": show["acceptance"]["id"], "digest": show["acceptance"]["digest"],
            "word": "accepted", "stale": false,
        })
    );
    assert_eq!(shown["candidate"]["head"], show["candidate"]["branchHead"]);
    assert_eq!(shown["candidate"]["tree"], show["candidate"]["tree"]);
    assert_eq!(
        shown["checks"],
        json!([
            { "name": "acceptance", "state": "returned" },
            { "name": "spec-conformance", "state": "returned" },
        ])
    );
    assert_eq!(shown["findings"], json!([]));
    assert_eq!(shown["tamper"], "clean");
    assert_eq!(shown["verdictsDigest"], show["verdictsDigest"]);
    assert_eq!(shown["authorityPaths"], 0);
    assert_eq!(shown["decision"], "none");
    assert_eq!(shown["delivery"], "none");

    assert_eq!(lands(&host, &shown, ("", ""), "one"), OK);
    let decision = f.show().1["decision"].clone();
    assert_eq!(decision["value"], "land");
    let reason = decision["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("one relayed ") && reason.ends_with(" assurance passkey"),
        "{reason}"
    );
}

/// Spec 183 section 3.6: what moved since the card refuses the land, and
/// nothing is appended or waived.
#[test]
fn relayed_land_is_refused_when_the_review_moved_since_the_card() {
    let f = judged(no_findings());
    let host = Host(&f);
    let shown = card(&host);
    let before = f.records();
    let other = "ab".repeat(32);
    for (member, value, word) in [
        ("head", &other[..40], "stale-head"),
        ("acceptance_digest", other.as_str(), "stale-acceptance"),
        ("verdicts", &other, "stale-verdicts"),
        ("decision_in_force", &other, "stale-decision"),
        ("verdicts", "none", "verdict-required"),
    ] {
        let note = format!("{member} {value}");
        assert_eq!(
            lands(&host, &shown, (member, value), &note),
            refused(word),
            "{member}"
        );
    }
    assert_eq!(f.records(), before);

    // A second clear verdict: the review is still clear, and not the one shown.
    f.verdict("spec-conformance", no_findings());
    let before = f.records();
    assert_eq!(
        lands(&host, &shown, ("", ""), "two"),
        refused("stale-verdicts")
    );
    // A finding: the host refuses before the verb.
    f.verdict("spec-conformance", two_findings());
    assert_eq!(
        lands(&host, &shown, ("", ""), "three"),
        refused("review-not-clear")
    );
    assert_eq!(f.records(), before + 1);
    assert_eq!(f.show().1["decision"], Value::Null);

    let entry = card(&host);
    assert_eq!(entry["findings"].as_array().unwrap().len(), 2);
    let text = entry.to_string();
    for prose in ["Spec-Drift-Waiver", "a.rs", "b.rs", "summary", "line"] {
        assert!(!text.contains(prose), "{prose}: {text}");
    }
}

/// Spec 183 section 3.6: an unchecked attempt and a review no judge has read
/// are landed at a desk only.
#[test]
fn relayed_land_is_refused_over_an_unclear_review() {
    let f = judged(no_findings());
    let host = Host(&f);
    tamper(&f, "unknown");
    let shown = card(&host);
    assert_eq!(shown["tamper"], "unchecked");
    assert_eq!(
        lands(&host, &shown, ("", ""), "one"),
        refused("review-not-clear")
    );

    let f = Fixture::accepted(Some(policy()));
    tamper(&f, "none-observed");
    let host = Host(&f);
    let shown = f.show().1;
    assert_eq!(shown["verdictsDigest"], "none");
    let subject = [
        ("run", Cbor::text(RUN)),
        ("attempt", Cbor::int(1).unwrap()),
        (
            "head",
            Cbor::text(shown["candidate"]["branchHead"].as_str().unwrap()),
        ),
        (
            "acceptance_digest",
            Cbor::text(shown["acceptance"]["digest"].as_str().unwrap()),
        ),
        ("verdicts", Cbor::text("ab".repeat(32))),
        ("decision_in_force", Cbor::text("none")),
    ];
    assert_eq!(
        host.relay("run.decide", &subject, Cbor::text("land"), "one"),
        refused("review-not-clear")
    );
    assert_eq!(f.show().1["decision"], Value::Null);
}

/// Hold with the digests `review show` answers, unconverted, and land over the
/// hold; an expectation since replaced is the verb's own stale word and appends
/// nothing.
#[test]
fn a_relayed_hold_and_land_join_at_the_digests_review_show_answers() {
    let f = judged(no_findings());
    let host = Host(&f);
    let first = card(&host);
    let acceptance = f.show().1["acceptance"]["digest"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(host.decides("review.hold", "hold", &acceptance, "none"), OK);
    let hold = f.show().1["decision"].clone();
    assert_eq!(hold["value"], "hold");
    let digest = hold["digest"].as_str().unwrap().to_string();
    for value in [&acceptance, &digest] {
        assert!(
            value.len() == 64 && value.bytes().all(|b| b"0123456789abcdef".contains(&b)),
            "a record digest is bare hex: {value}"
        );
    }

    let before = f.records();
    assert_eq!(
        lands(&host, &first, ("", ""), "early"),
        refused("stale-decision")
    );
    let held = ("decision_in_force", digest.as_str());
    let mut moved = first.clone();
    moved["acceptance"] = json!("none");
    assert_eq!(
        lands(&host, &moved, held, "none"),
        refused("stale-acceptance")
    );
    assert_eq!(f.records(), before, "a stale expectation appends nothing");
    assert_eq!(lands(&host, &first, held, "over the hold"), OK);
    assert_eq!(f.show().1["decision"]["value"], "land");
}

/// A hold bound to the attempt alone, as spec 186's smaller act signs it.
fn holds(host: &Host<'_>, attempt: i64, note: &str) -> (Outcome, Option<String>) {
    let subject = [
        ("run", Cbor::text(RUN)),
        ("attempt", Cbor::int(attempt).unwrap()),
    ];
    host.relay("review.hold", &subject, Cbor::text("hold"), note)
}

/// Spec 186 section 3.5: the smaller act holds a run with no acceptance.
#[test]
fn relayed_hold_needs_no_acceptance() {
    let f = Fixture::new(None);
    f.run();
    assert_eq!(f.show().1["acceptance"], "not-recorded");
    assert_eq!(holds(&Host(&f), 1, "one"), OK);
    assert_eq!(f.show().1["decision"]["value"], "hold");
}

/// Spec 186 sections 3.3 and 3.5: the smaller act replaces a land recorded at
/// the desk since, which the larger one that names the decision does not; and
/// neither holds a later attempt.
#[test]
fn relayed_hold_is_bound_to_its_attempt_and_to_the_decision_only_where_signed() {
    let f = Fixture::accepted(None);
    let host = Host(&f);
    let acceptance = f.show().1["acceptance"]["digest"]
        .as_str()
        .unwrap()
        .to_string();
    let larger = |decision: &str| host.decides("review.hold", "hold", &acceptance, decision);
    let (code, answer) = f.verb(&["review", "land"], &["rae", "read it"]);
    assert_eq!(code, 0, "{answer}");
    let before = f.records();
    assert_eq!(larger("none"), refused("stale-decision"));
    assert_eq!(f.records(), before, "a stale expectation appends nothing");
    assert_eq!(f.show().1["decision"]["value"], "land");
    assert_eq!(holds(&host, 1, "one"), OK);
    let decision = f.show().1["decision"].clone();
    assert_eq!(decision["value"], "hold");

    intent(&f, RUN, 2);
    let before = f.records();
    let digest = decision["digest"].as_str().unwrap();
    assert_eq!(larger(digest), refused("stale-attempt"));
    assert_eq!(holds(&host, 1, "two"), refused("stale-attempt"));
    assert_eq!(f.records(), before, "a stale expectation appends nothing");
}

/// A live attempt in the fixture's record, holding the calls given as open
/// or answered questions in turn.
fn live_run(f: &Fixture) {
    intent(f, ASKS, 1);
}

/// The intent of an attempt.
fn intent(f: &Fixture, run: &str, attempt: u32) {
    let entry = statecraft_run::record::Entry {
        kind: statecraft_run::record::Kind::Intent,
        run_id: run.into(),
        attempt,
        subject: statecraft_run::session::INTENT_SUBJECT.into(),
        idempotency_key: None,
        effect_id: statecraft_run::record::Identity::Absent,
        detail: json!({ "baseCommit": "base" }),
    };
    let id = format!("{run}/{attempt}/intent");
    f.chain().append(&id, AT, &entry).unwrap();
}

const ASKS: &str = "188-asks";
const AT: &str = "2026-12-23T00:00:00Z";

/// Raise a question for a call of `tool`; its id, its record's hash and its
/// input's digest.
fn ask(f: &Fixture, tool: &str, input: &str) -> (String, String, String) {
    let call = HeldCall {
        call: format!("c-{input}"),
        call_digest: "a".repeat(64),
        tool_name: tool.into(),
        tool_use_id: format!("toolu_{input}"),
        input_digest: input.repeat(32),
        input: "{}".into(),
        input_truncated: false,
    };
    let mut chain = f.chain();
    let Raise::Question(id) =
        question::raise(&mut chain, ASKS, 1, &call, 1_793_000_000, 1800, AT).unwrap()
    else {
        panic!("a defect")
    };
    let hash = chain.records().last().unwrap().record_hash.clone();
    (id, hash, input.repeat(32))
}

fn state_of(f: &Fixture, id: &str) -> State {
    question::fold(&f.chain()).get(id).unwrap().state
}

fn answers(
    host: &Host<'_>,
    kind: &str,
    id: &str,
    state: Option<(i64, &str, &str)>,
    note: &str,
) -> (Outcome, Option<String>) {
    let (subject, word) = call_act(kind, id, state);
    host.relay(kind, &subject, Cbor::text(word), note)
}

/// The subject and the decision's word of an allow or a deny.
fn call_act(
    kind: &str,
    id: &str,
    state: Option<(i64, &str, &str)>,
) -> (Vec<(&'static str, Cbor)>, &'static str) {
    let mut subject = vec![("run", Cbor::text(ASKS)), ("question", Cbor::text(id))];
    if let Some((attempt, call, input)) = state {
        subject.extend([
            ("attempt", Cbor::int(attempt).unwrap()),
            ("call", Cbor::text(call)),
            ("input", Cbor::text(input)),
        ]);
    }
    let word = if kind == "call.allow" {
        "allow-once"
    } else {
        "deny"
    };
    (subject, word)
}

/// Spec 188 section 3.8 against the product's own record: only the state the
/// question holds is allowed, and any other records nothing.
#[test]
fn relayed_state_an_allow_joins_at_the_question_the_record_holds() {
    let f = Fixture::new(None);
    live_run(&f);
    let host = Host(&f);
    let (first, first_hash, first_input) = ask(&f, "Write", "1a");
    let deny = |id: &str, note: &str| answers(&host, "call.deny", id, None, note);
    assert_eq!(deny(&first, "no"), OK);
    assert_eq!(state_of(&f, &first), State::Denied);

    let (id, hash, input) = ask(&f, "Write", "2b");
    let allow = |attempt, call: &str, input: &str, note: &str| {
        answers(&host, "call.allow", &id, Some((attempt, call, input)), note)
    };
    let before = f.records();
    assert_eq!(
        allow(1, &first_hash, &input, "one"),
        refused("stale-question")
    );
    assert_eq!(allow(1, &hash, &first_input, "two"), refused("stale-input"));
    assert_eq!(allow(2, &hash, &input, "three"), refused("stale-attempt"));
    assert_eq!(f.records(), before, "a stale expectation appends nothing");
    assert_eq!(state_of(&f, &id), State::Open);
    assert_eq!(allow(1, &hash, &input, "four"), OK);
    assert_eq!(state_of(&f, &id), State::Allowed);
    assert_eq!(f.records(), before + 1);
    // Answered since: the first answer stands.
    assert_eq!(
        allow(1, &hash, &input, "five"),
        refused("question-not-open")
    );
}

/// A tool whose name was withheld from the phone is allowed at the desk only.
#[test]
fn relayed_state_a_withheld_tool_is_allowed_at_the_desk() {
    let f = Fixture::new(None);
    live_run(&f);
    let host = Host(&f);
    let (id, hash, input) = ask(&f, "a tool", "3c");
    let state = Some((1, hash.as_str(), input.as_str()));
    assert_eq!(
        answers(&host, "call.allow", &id, state, "yes"),
        refused("tool-withheld")
    );
    assert_eq!(state_of(&f, &id), State::Open);
    let root = f.root();
    let desk = ["run", "answer", &root, ASKS, &id, "allow", "rae", "read it"];
    assert_eq!(host.envelope(&desk)["exitCode"], 0);
    assert_eq!(state_of(&f, &id), State::Allowed);
}

/// Spec 188 section 3.1 rule 1 at the desk, and while a run holds the lock.
#[test]
fn relayed_state_the_verb_takes_each_operand_once_anywhere_before_the_note() {
    let f = Fixture::new(None);
    live_run(&f);
    let host = Host(&f);
    let (id, hash, input) = ask(&f, "Write", "4d");
    let root = f.root();
    let run = |rest: &[&str]| {
        let mut args = vec!["run", "answer", &root, ASKS, &id, "deny", "rae"];
        args.extend(rest);
        host.envelope(&args)
    };
    for usage in [
        &["why", "--expect-attempt"][..],
        &["why", "--expect-attempt", "--note", "n"],
        &["why", "--expect-input="],
        &["why", "--expect-attempt", "1", "--expect-attempt=1"],
        &["--expect-attempt", "1"],
    ] {
        let v = run(usage);
        assert_eq!(v["exitCode"], 3, "{usage:?}: {v}");
    }
    let v = run(&["why", "--expect-question", "none"]);
    assert_eq!(v["exitCode"], 2);
    assert_eq!(v["error"]["kind"], "stale");
    assert_eq!(v["error"]["details"]["reason"], "stale-question");
    assert_eq!(v["error"]["details"]["expected"], "none");
    assert_eq!(v["error"]["details"]["current"], hash.as_str());

    // A live run holds the lock: a mismatch queues nothing, and the request
    // of a match carries what the supervisor compares again.
    let target = Path::new(&root);
    let home = f.home.path().to_path_buf();
    let held = statecraft_run::lock::try_acquire(&home, target).unwrap();
    let v = run(&["why", "--expect-input", "none"]);
    assert_eq!(v["error"]["details"]["reason"], "stale-input");
    assert!(
        question::pending(&home, target)
            .unwrap()
            .requests
            .is_empty()
    );
    let v = run(&[
        &format!("--expect-input={input}"),
        "not",
        "--expect-attempt",
        "1",
        "this",
        "--note",
        "ask first",
    ]);
    assert_eq!(v["report"]["queued"], true, "{v}");
    let pending = question::pending(&home, target).unwrap().requests;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].1.reason, "not this");
    assert_eq!(pending[0].1.note.as_deref(), Some("ask first"));
    assert_eq!(pending[0].2.attempt.as_deref(), Some("1"));
    assert_eq!(pending[0].2.question, None);
    assert_eq!(pending[0].2.input.as_deref(), Some(input.as_str()));
    drop(held);
}

/// Spec 189, against a held repository lock, as a live run holds it, and the
/// supervisor's own functions taking the queue.
struct Live<'a> {
    host: Host<'a>,
    held: Option<statecraft_run::lock::Held>,
}

impl<'a> Live<'a> {
    fn new(f: &'a Fixture) -> Self {
        live_run(f);
        let held = statecraft_run::lock::try_acquire(f.home.path(), f.target.path()).unwrap();
        Live {
            host: Host(f),
            held: Some(held),
        }
    }

    fn allow(&self, q: &(String, String, String), note: &str) {
        let (subject, word) = call_act("call.allow", &q.0, Some((1, &q.1, &q.2)));
        let reply = self
            .host
            .reply("call.allow", &subject, Cbor::text(word), note);
        assert_eq!(reply, Reply::Queued);
        // An earlier act's answer is still kept: the hub has taken none here.
        let known = self.host.look(1);
        assert!(known.iter().all(|a| a.0 != note), "queued is no answer");
    }

    fn halt(&self, head: &str, note: &str) {
        let decision = Cbor::map()
            .with("value", Cbor::text("halt"))
            .unwrap()
            .with("scope", Cbor::text("all"))
            .unwrap();
        let subject = [("halt_head", Cbor::text(head))];
        let reply = self.host.reply("repository.halt", &subject, decision, note);
        assert_eq!(reply, Reply::Queued);
    }

    fn take_answers(&self) {
        let f = self.host.0;
        question::apply_pending(
            &mut f.chain(),
            f.home.path(),
            f.target.path(),
            1_793_000_001,
            AT,
        )
        .unwrap();
    }

    fn take_halts(&self) -> statecraft_run::halt::Drained {
        let f = self.host.0;
        statecraft_run::halt::drain(&mut f.chain(), f.home.path(), f.target.path()).unwrap()
    }

    fn end_attempt(&self) {
        let entry = statecraft_run::record::Entry {
            kind: statecraft_run::record::Kind::Outcome,
            run_id: ASKS.into(),
            attempt: 1,
            subject: statecraft_run::session::OUTCOME_SUBJECT.into(),
            idempotency_key: None,
            effect_id: statecraft_run::record::Identity::Absent,
            detail: json!({ "outcome": "interrupted" }),
        };
        let mut chain = self.host.0.chain();
        chain.append("asks/1/outcome", AT, &entry).unwrap();
    }
}

fn ok(note: &str) -> (String, Outcome, Option<String>) {
    (note.into(), Outcome::Ok, None)
}

fn not(note: &str, reason: &str) -> (String, Outcome, Option<String>) {
    (note.into(), Outcome::Refused, Some(reason.into()))
}

#[test]
fn queued_allow_is_ok_once_the_supervisor_records_it() {
    let f = Fixture::new(None);
    let live = Live::new(&f);
    let q = ask(&f, "Write", "1a");
    live.allow(&q, "one");
    // Nobody takes the queue: no time makes it an answer.
    assert_eq!(live.host.look(9), []);
    live.take_answers();
    assert_eq!(live.host.look(9), [ok("one")]);
    // Kept until the hub has it, then gone.
    assert_eq!(live.host.look(9), [ok("one")]);
    owed::taken(
        &live.host.dir(),
        CELL,
        [&statecraft_hosted::hub::Acked::new("one", Outcome::Ok, "")],
    );
    assert_eq!(live.host.look(9), []);
}

#[test]
fn queued_allow_the_record_can_no_longer_take_is_refused() {
    // Another answer, recorded first.
    let f = Fixture::new(None);
    let live = Live::new(&f);
    let q = ask(&f, "Write", "1a");
    live.allow(&q, "one");
    let desk = question::Answer {
        run_id: ASKS.into(),
        question_id: q.0.clone(),
        decision: question::Decision::Deny,
        operator: "ada".into(),
        reason: "not this".into(),
        note: None,
        origin: Some(statecraft_run::input::Origin::Cli),
        answerer: None,
        at: AT.into(),
    };
    question::record_answer(&mut f.chain(), &desk, 1_793_000_001, AT).unwrap();
    assert_eq!(live.host.look(1), [not("one", "question-not-open")]);
    live.take_answers();
    assert_eq!(live.host.look(1), [not("one", "question-not-open")]);

    // Its question expired, and then its attempt ended.
    let q = ask(&f, "Write", "2b");
    live.allow(&q, "two");
    question::expire(&mut f.chain(), &q.0, question::EXPIRY_PASSED, AT).unwrap();
    live.end_attempt();
    assert!(live.host.look(1).contains(&not("two", "question-not-open")));

    // Its attempt ended and nothing ended the question.
    let f = Fixture::new(None);
    let live = Live::new(&f);
    let q = ask(&f, "Write", "3c");
    live.allow(&q, "three");
    live.end_attempt();
    assert_eq!(live.host.look(1), [not("three", "attempt-ended")]);
}

/// Two stops expecting the same head: the first is recorded, and the second,
/// whose note quotes the first act's ending, is stale. Neither is taken for
/// the other.
#[test]
fn queued_stops_are_told_apart_by_the_end_of_their_reason() {
    let f = Fixture::new(None);
    let live = Live::new(&f);
    live.halt("none", "one");
    let requests = std::fs::read_to_string(live.host.dir().file(owed::FILE)).unwrap();
    let kept: Value = serde_json::from_str(&requests).unwrap();
    let id = kept["acts"][0]["actId"].as_str().unwrap();
    let quoting = format!("as relayed {id} from {CELL}");
    live.halt("none", &quoting);
    assert_eq!(live.host.look(1), []);
    let drained = live.take_halts();
    assert_eq!((drained.applied.len(), drained.stale.len()), (1, 1));
    assert_eq!(live.host.look(1), [ok("one"), not(&quoting, "stale-halt")]);

    // The attempt says that a stop was asked of it while it lives.
    let facts = Facts {
        label: "h",
        version: "0",
        heartbeat_secs: 15,
        applied_generation: None,
        acked: &[],
        update: json!("none"),
        unapplied: json!([]),
        last_input_at: Value::Null,
        push_mode: Value::Null,
    };
    let attempts = || state::host_state(&live.host, CELL, &facts)["attempts"].clone();
    assert_eq!(attempts()[0]["stop"], "stop-requested");
    live.end_attempt();
    assert_eq!(attempts(), json!([]));
}

/// Section 5 item 1: one last look at the expiry, whose answer is given once,
/// and an act still of unknown fate is dropped with none.
#[test]
fn queued_act_is_dropped_when_its_delivery_expires() {
    let f = Fixture::new(None);
    let live = Live::new(&f);
    let q = ask(&f, "Write", "1a");
    live.allow(&q, "one");
    live.take_answers();
    assert_eq!(live.host.look(10), [ok("one")]);
    assert_eq!(live.host.look(10), []);
    let q = ask(&f, "Write", "2b");
    live.allow(&q, "two");
    assert_eq!(live.host.look(10), []);
    live.take_answers();
    assert_eq!(live.host.look(1), [], "nothing is owed any more");
}

/// A read that a stop ended, or that fails, decides and drops nothing.
#[test]
fn queued_act_is_kept_when_its_record_cannot_be_read() {
    struct Unread<'a>(&'a Host<'a>);
    impl Reader for Unread<'_> {
        fn idle(&self) -> Result<std::time::Duration, Reason> {
            Err("unsupported")
        }
        fn report(&self, _: &[&str]) -> Result<Value, Reason> {
            Err("verb-refused")
        }
        fn declaration(&self, root: &Path) -> Result<Option<Vec<u8>>, Reason> {
            self.0.declaration(root)
        }
    }
    let f = Fixture::new(None);
    let live = Live::new(&f);
    let q = ask(&f, "Write", "1a");
    live.allow(&q, "one");
    live.take_answers();
    let dir = live.host.dir();
    assert_eq!(owed::look(&dir, &Unread(&live.host), CELL, 1, || false), []);
    assert_eq!(owed::look(&dir, &live.host, CELL, 99, || true), []);
    assert_eq!(
        owed::look(&dir, &live.host, "https://other.example", 1, || false),
        []
    );
    assert_eq!(live.host.look(1), [ok("one")]);
}

#[test]
fn queued_kinds_with_no_live_run_are_answered_at_once() {
    let f = Fixture::new(None);
    let mut live = Live::new(&f);
    live.held = None;
    let q = ask(&f, "Write", "1a");
    let state = Some((1, q.1.as_str(), q.2.as_str()));
    assert_eq!(answers(&live.host, "call.allow", &q.0, state, "one"), OK);
    assert_eq!(live.host.halts("halt", "all", "none", "two"), OK);
}
