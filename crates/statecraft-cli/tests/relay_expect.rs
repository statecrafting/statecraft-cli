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
use review_fixture::{Fixture, RUN};
use serde_json::{Value, json};
use statecraft_envelope::cbor::encode;
use statecraft_envelope::value::Value as Cbor;
use statecraft_host::dir::HostDir;
use statecraft_host::relay::{self, Answered, Context, Invoke};
use statecraft_host::state::{self, Facts, Reader, Reason};
use statecraft_hosted::hub::{Delivery, Outcome};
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
        let facts = Facts {
            label: "h",
            version: "0",
            heartbeat_secs: 15,
            applied_generation: None,
            acked: &[],
            update: json!("none"),
            unapplied: json!([]),
            last_input_at: Value::Null,
        };
        state::host_state(self, CELL, &facts)["halt"][0].clone()
    }

    /// Relay one act and answer what the cell would be told.
    fn relay(
        &self,
        kind: &str,
        subject: &[(&str, Cbor)],
        decision: Cbor,
        note: &str,
    ) -> (Outcome, Option<String>) {
        let home = self.0.operator_home.path();
        pin(home);
        let bytes = act(kind, subject, decision, note);
        let grants = matches!(kind, "run.decide" | "repository.resume");
        let mut body = act_file(&bytes, &issuer(), if grants { "idp" } else { "session" });
        body["expect"] = json!({});
        let projects = state::projects(self, CELL).unwrap();
        let answer = relay::answer(
            &Context {
                dir: &HostDir::new(home.join(".statecraft-host")),
                origin: CELL,
                projects: &projects,
                invoke: self,
                update: None,
            },
            &Delivery {
                delivery_id: "1d2e3f40-5a6b-4c7d-8e9f-0a1b2c3d4e5f".into(),
                kind: relay::KIND.into(),
                body,
                created: 1,
                expires: 2,
            },
        );
        (answer.outcome(), answer.reason().map(str::to_string))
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

/// Hold and land with the digests `review show` answers, unconverted; one
/// since replaced is the verb's own stale word and appends nothing.
#[test]
fn a_relayed_hold_and_land_join_at_the_digests_review_show_answers() {
    let f = Fixture::accepted(None);
    let host = Host(&f);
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
        host.decides("run.decide", "land", &acceptance, "none"),
        refused("stale-decision")
    );
    assert_eq!(
        host.decides("run.decide", "land", "none", &digest),
        refused("stale-acceptance")
    );
    assert_eq!(f.records(), before, "a stale expectation appends nothing");
    assert_eq!(host.decides("run.decide", "land", &acceptance, &digest), OK);
    assert_eq!(f.show().1["decision"]["value"], "land");
}
