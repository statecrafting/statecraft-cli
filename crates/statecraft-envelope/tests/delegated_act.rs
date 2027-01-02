//! Statecraft-cli spec 172 section 3.6 for a `spec.ratify`, against the
//! platform's vector, copied byte for byte from statecrafting/statecraft at
//! a02462064a51df36bb8de4fde49bb574a33b8fc3,
//! `crates/statecraft-trust/tests/vectors/delegated-act-v1.json` (test keys
//! only). The vector exercises no evidence reader: the rows of spec 218 section
//! 3.5 are read from bundles made here.

#[path = "support/delegated_bundle.rs"]
mod delegated_bundle;
#[path = "support/delegated_change.rs"]
mod delegated_change;
#[path = "support/delegated_setup.rs"]
mod delegated_setup;

use delegated_change::{Change, Shown, answer, item, judged, made, sha1};
use delegated_setup::{Line, OTHER, TREE, accepted, session, verdict};
use serde_json::{Map, Value as Json, json};
use statecraft_envelope::cbor;
use statecraft_envelope::cell_act::{Pinned, Pins};
use statecraft_envelope::delegated_act::{
    Answer, DelegatedAct, Judged, MALFORMED, ROOT_SET_NOT_PINNED,
};
use statecraft_envelope::hash::sha256_hex;
use statecraft_envelope::host::{HostDomain, HostSignatureLine};
use statecraft_envelope::passkey::Credential;
use statecraft_envelope::value::Value;

const VECTOR: &str = include_str!("vectors/delegated-act-v1.json");
const VECTOR_SHA256: &str = "ad4a125eaf203a85830bfbd7d8dda9674e6fb02f4ede60f00dd4daeec56118d2";

fn vector() -> Json {
    assert_eq!(sha256_hex(VECTOR.as_bytes()), VECTOR_SHA256);
    serde_json::from_str(VECTOR).unwrap()
}

fn unhex(v: &Json) -> Vec<u8> {
    hex::decode(v.as_str().unwrap()).unwrap()
}

fn pins(v: &Json) -> Pins {
    let text = |v: &Json| v.as_str().unwrap().to_string();
    Pins {
        cell: text(&v["owners"]["cell"]),
        repository: text(&v["repository"]),
        verifier: "0.5.0".into(),
        credentials: v["owners"]["owners"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| Pinned {
                owner: text(&o["sub"]),
                credential: Credential {
                    id: unhex(&o["credential_id"]),
                    cose_key: unhex(&o["cose_public"]),
                },
            })
            .collect(),
        root_set: Some(text(&v["root_set"]["sha256"])),
        delegated: true,
    }
}

/// RFC 7396.
fn merge(target: &mut Json, patch: &Json) {
    let Some(patch) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    let target = target.as_object_mut().unwrap();
    for (k, v) in patch {
        if v.is_null() {
            target.remove(k);
        } else {
            merge(target.entry(k.clone()).or_insert(Json::Null), v);
        }
    }
}

fn read(bundle: &Json, pins: &Pins) -> Result<Judged, &'static str> {
    DelegatedAct::read(&serde_json::to_vec(bundle).unwrap(), pins).map(|b| b.judge(pins, None))
}

/// The vector's `parts`, from our answers.
fn parts(j: &Judged) -> Json {
    let word = |a: Answer| json!(a.err().unwrap_or("passes"));
    json!({
        "chain": word(j.chain),
        "policy": j.policy.map(word),
        "mode": j.mode.map(word),
        "grant_assertion": word(j.grant_assertion),
        "grant_delegate": word(j.grant_delegate),
        "grant_scope": word(j.grant_scope),
        "grant_expiry": word(j.grant_expiry),
        "revocations": word(j.revocations),
        "signature": word(j.signature),
        "freshness": word(j.freshness),
        "issuer": word(j.issuer),
    })
}

#[test]
fn every_case_is_refused_as_the_platform_says() {
    let v = vector();
    let pins = pins(&v);
    let mut seen = (0, 0);
    let mut differ = Map::new();
    // Spec 218 section 3.3: the gate no longer refuses for the two limits only
    // the cell can check. The platform's text and this vector are to follow.
    let named = [("limit-cap", "cap"), ("limit-distinct", "distinct")];
    for c in v["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut bundle = v["whole"].clone();
        merge(&mut bundle, &c["patch"]);
        let (word, got) = match read(&bundle, &pins) {
            Ok(j) => {
                seen.0 += 1;
                // No record is asked of a ratification.
                assert_eq!((j.evidence, j.binding), (Ok(()), Ok(())), "{name}");
                (j.refusal(), parts(&j))
            }
            Err(word) => {
                seen.1 += 1;
                (Some(word), Json::Null)
            }
        };
        if let Some((_, limit)) = named.iter().find(|(case, _)| *case == name) {
            assert_eq!(c["parts"]["mode"], "delegation-not-admitted", "{name}");
            let mut want = c["parts"].clone();
            want["mode"] = json!("passes");
            assert_eq!(got, want, "{name}");
            // What is left is what refuses the bundle without the limit.
            let j = read(&bundle, &pins).unwrap();
            let without = read(&v["whole"], &pins).unwrap().refusal();
            assert_eq!(
                (j.refusal(), j.cell_only),
                (without, vec![*limit]),
                "{name}"
            );
            continue;
        }
        let refused = c["refused"].as_array().unwrap();
        if got != c["parts"] || !refused.contains(&json!(word)) {
            differ.insert(
                name.into(),
                json!({"word": word, "got": got, "case": c["parts"]}),
            );
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
    assert_eq!(seen, (28, 19));
}

/// The root set is pinned by the SHA-256 of its bytes, and by nothing else.
#[test]
fn a_root_set_is_read_only_when_its_bytes_are_the_pinned_ones() {
    let v = vector();
    let whole = &v["whole"];
    assert!(read(whole, &pins(&v)).is_ok());
    let other = v["root_set"]["blake3"].as_str().unwrap().to_string();
    for root_set in [None, Some(other)] {
        let pins = Pins {
            root_set,
            ..pins(&v)
        };
        assert_eq!(read(whole, &pins), Err(ROOT_SET_NOT_PINNED));
    }
    // Pinned or not, bytes that are no version 3 set admit nothing.
    let mut bundle = whole.clone();
    bundle["rootSet"] = json!(hex::encode(b"{}"));
    let pins = Pins {
        root_set: Some(sha256_hex(b"{}")),
        ..pins(&v)
    };
    assert_eq!(read(&bundle, &pins), Err(MALFORMED));
}

/// A chain in another form, or with a member it does not have, is no part of the
/// bundle; and a member named twice is refused.
#[test]
fn the_form_is_held_inside_the_chain_and_against_a_repeated_member() {
    let v = vector();
    let pins = pins(&v);
    for patch in [
        json!({"chain": {"format": "statecraft/authority-chain/v2"}}),
        json!({"chain": {"note": "x"}}),
        json!({"grant": {"assertion": null}}),
        json!({"rootSet": null}),
    ] {
        let mut bundle = v["whole"].clone();
        merge(&mut bundle, &patch);
        assert_eq!(read(&bundle, &pins), Err(MALFORMED), "{patch}");
    }
    let text = serde_json::to_string(&v["whole"]).unwrap();
    let twice = text.replacen('{', "{\"revocations\":[],", 1);
    assert_eq!(
        DelegatedAct::read(twice.as_bytes(), &pins).err(),
        Some(MALFORMED)
    );
}

/// An act for another repository or cell than the pinned one is not for this
/// gate, whatever else passes.
#[test]
fn an_act_is_of_the_pinned_cell_and_repository() {
    let v = vector();
    let elsewhere = [
        Pins {
            repository: "2".repeat(64),
            ..pins(&v)
        },
        Pins {
            cell: "https://other.statecraft.test".into(),
            ..pins(&v)
        },
    ];
    for pins in elsewhere {
        let judged = read(&v["whole"], &pins).unwrap();
        assert_eq!(judged.binding, Err("act-not-binding"));
    }
}

const AUTHOR_IS_JUDGE: Option<&str> = Some("delegate-is-author");
const OTHER_TREE: &str = "0110110110110110110110110110110110110110";

fn uncited(line: Line) -> Shown {
    Shown { line, cited: false }
}

/// The index of the record of `subject` in [`judged`].
const SESSION: usize = 0;
const ACCEPTANCE: usize = 1;
const JUDGE: usize = 2;

fn with(change: impl FnOnce(&mut Change)) -> Change {
    let mut c = judged();
    change(&mut c);
    c
}

/// A judge of the accepted content, in `session`.
fn judge_in(c: &Change, word: &str, session: &str) -> Line {
    verdict(30, word, session, &c.records[ACCEPTANCE].line.digest())
}

/// The change handed in again by the run's second attempt, unchanged, whose
/// acceptance reads `word`.
fn second_author(c: &mut Change, word: &str) {
    let mut again = accepted(2, 25, TREE).second();
    again.detail["word"] = json!(word);
    c.records.push(uncited(session(24, "second").second()));
    c.records.push(uncited(again));
}

#[test]
fn author_records_and_a_judge_in_another_session_admit() {
    let j = answer(&judged());
    assert_eq!(j.refusal(), None, "{j:?}");
    assert!(j.cell_only.is_empty());

    let admitted = [
        ("two authors", with(|c| second_author(c, "accepted"))),
        (
            "a judge that is not cited and found nothing out",
            with(|c| {
                let line = judge_in(c, "no-verdict", "writer");
                c.records.push(uncited(line));
            }),
        ),
        (
            "the session of an attempt with no acceptance",
            with(|c| c.records.push(uncited(session(24, "judge").second()))),
        ),
        (
            "the cell's entry names another run",
            with(|c| c.entry_names = Some("run-9")),
        ),
        (
            "an attempt that handed in other content, in the judge's session",
            with(|c| {
                c.records.push(uncited(session(24, "judge").second()));
                let other = accepted(2, 25, OTHER_TREE).second();
                c.records.push(uncited(other));
            }),
        ),
    ];
    for (name, c) in admitted {
        assert_eq!(answer(&c).refusal(), None, "{name}");
    }
}

#[test]
fn author_records_that_do_not_show_who_wrote_it_refuse() {
    let refused = [
        (
            "no session record",
            with(|c| drop(c.records.remove(SESSION))),
        ),
        (
            "no acceptance",
            with(|c| drop(c.records.remove(ACCEPTANCE))),
        ),
        (
            "the session of another attempt",
            with(|c| c.records[SESSION].line.attempt = 2),
        ),
        (
            "another host signed the session",
            with(|c| c.records[SESSION].line.signed = Some(OTHER)),
        ),
        (
            "an empty session",
            with(|c| c.records[SESSION].line.detail["session"] = json!("")),
        ),
        ("another tree", with(|c| c.tree = sha1(OTHER_TREE))),
        (
            "the same id in another format",
            with(|c| c.tree.as_mut().unwrap().format = "sha256".into()),
        ),
        ("no tree to compare", with(|c| c.tree = None)),
        (
            "the session by a key nobody enrolled",
            with(|c| c.records[SESSION].line.signed = None),
        ),
        (
            "the acceptance by a key nobody enrolled",
            with(|c| c.records[ACCEPTANCE].line.signed = None),
        ),
        (
            "the judge by a key nobody enrolled",
            with(|c| c.records[JUDGE].line.signed = None),
        ),
        ("no judge", with(|c| drop(c.records.remove(JUDGE)))),
        (
            "a judge that found nothing out",
            with(|c| c.records[JUDGE].line.detail["verdict"] = json!("no-verdict")),
        ),
        (
            "a cited session record",
            with(|c| c.records[SESSION].cited = true),
        ),
        (
            "one of two authors without a session",
            with(|c| {
                second_author(c, "accepted");
                c.records
                    .retain(|r| r.line.attempt == 1 || r.line.subject == "acceptance");
            }),
        ),
    ];
    for (name, c) in refused {
        assert_eq!(answer(&c).refusal(), AUTHOR_IS_JUDGE, "{name}");
    }
    // An acceptance that does not read `accepted`, and the judge names it.
    let c = with(|c| {
        c.records[ACCEPTANCE].line.detail["word"] = json!("not-accepted");
        c.records[JUDGE].line = judge_in(c, "no-findings", "judge");
    });
    assert_eq!(answer(&c).refusal(), AUTHOR_IS_JUDGE);
    // The attempt's acceptance was replaced by a later one.
    let c = with(|c| c.records.push(uncited(accepted(2, 25, TREE))));
    assert_eq!(answer(&c).refusal(), AUTHOR_IS_JUDGE);
}

/// Every session that wrote this content is an author's, whatever became of the
/// attempt, and no cited judge may be one of them.
#[test]
fn author_sessions_are_compared_with_every_cited_judge() {
    let judge = |c: &mut Change, who: &str| {
        c.records[JUDGE].line = judge_in(c, "no-findings", who);
    };
    for who in ["writer", "second"] {
        for word in ["accepted", "not-accepted"] {
            let c = with(|c| {
                second_author(c, word);
                judge(c, who);
            });
            assert_eq!(answer(&c).refusal(), AUTHOR_IS_JUDGE, "{who} {word}");
        }
        let c = with(|c| {
            c.records.push(uncited(session(23, "second")));
            judge(c, who);
        });
        assert_eq!(answer(&c).refusal(), AUTHOR_IS_JUDGE, "two sessions: {who}");
    }
    // An acceptance that names no tree: an author like any other.
    for (who, refusal) in [("second", AUTHOR_IS_JUDGE), ("judge", None)] {
        let c = with(|c| {
            second_author(c, "not-accepted");
            let last = c.records.last_mut().unwrap();
            last.line.detail.as_object_mut().unwrap().remove("tree");
            judge(c, who);
        });
        assert_eq!(answer(&c).refusal(), refusal, "no tree: {who}");
    }
    // A cited judge of another attempt's acceptance says nothing of this one.
    let c = with(|c| {
        second_author(c, "accepted");
        let named = c.records.last().unwrap().line.digest();
        let line = verdict(30, "no-findings", "third", &named);
        c.records.push(Shown { line, cited: true });
    });
    assert_eq!(answer(&c).refusal(), AUTHOR_IS_JUDGE);
    // A second cited judge is asked the same as the first.
    let c = with(|c| {
        let line = judge_in(c, "no-findings", "writer");
        c.records.push(Shown { line, cited: true });
    });
    assert_eq!(answer(&c).refusal(), AUTHOR_IS_JUDGE);
}

#[test]
fn author_or_not_a_judges_findings_bar() {
    for (cited, signed) in [(false, true), (true, true), (false, false)] {
        let c = with(|c| {
            let mut line = judge_in(c, "findings", "writer");
            if !signed {
                line.signed = None;
            }
            c.records.push(Shown { line, cited });
        });
        assert_eq!(
            answer(&c).refusal(),
            Some("judge-findings"),
            "{cited} {signed}"
        );
    }
}

/// Findings are about the tree of the acceptance they name, and about the
/// candidate where that one is missing or names none (spec 219 section 3.2).
#[test]
fn author_or_not_findings_about_another_tree_are_not_read() {
    let other = json!("ab".repeat(20));
    for (tree, held, refusal) in [
        (other.clone(), true, None),
        (json!(TREE), true, Some("judge-findings")),
        (Json::Null, true, Some("judge-findings")),
        (other, false, Some("judge-findings")),
    ] {
        let c = with(|c| {
            second_author(c, "accepted");
            let mut acceptance = c.records.pop().unwrap().line;
            acceptance.detail["tree"] = tree.clone();
            let line = verdict(30, "findings", "third", &acceptance.digest());
            if held {
                c.records.push(uncited(acceptance));
            }
            c.records.push(uncited(line));
        });
        assert_eq!(answer(&c).refusal(), refusal, "{tree} {held}");
    }
}

/// Spec 222: the gate reads the same authors as the evaluator. An attempt is one
/// host's, and a replaced acceptance of the content still makes an author.
#[test]
fn author_is_one_hosts_attempt_and_stays_one_when_replaced() {
    let other = "ab".repeat(20);
    let word = |judge: &str, more: Vec<Line>| {
        let c = with(|c| {
            let named = c.records[ACCEPTANCE].line.digest();
            c.records[JUDGE].line = verdict(22, "no-findings", judge, &named);
            c.records.extend(more.into_iter().map(uncited));
        });
        answer(&c).refusal()
    };
    let second = |later: Line| {
        vec![
            session(23, "second").second(),
            accepted(2, 24, TREE).second(),
            later.second(),
        ]
    };
    let mut none = accepted(3, 25, TREE);
    none.detail["tree"] = Json::Null;
    for later in [accepted(3, 25, &other), none.clone()] {
        assert_eq!(word("second", second(later.clone())), AUTHOR_IS_JUDGE);
        assert_eq!(word("third", second(later)), None);
    }
    // One without a tree counts while it is in force, and not once replaced.
    let of_none = |last: u32| {
        vec![
            session(23, "second").second(),
            none.clone().second(),
            accepted(last, 26, &other).second(),
        ]
    };
    assert_eq!(word("second", of_none(2)), AUTHOR_IS_JUDGE);
    assert_eq!(word("second", of_none(4)), None);

    let twin = |tree: &str| {
        vec![
            session(23, "twin").by(Some(OTHER)),
            accepted(2, 24, tree).by(Some(OTHER)),
        ]
    };
    assert_eq!(word("twin", twin(TREE)), AUTHOR_IS_JUDGE);
    assert_eq!(word("third", twin(TREE)), None);
    assert_eq!(word("twin", twin(&other)), None);

    // One record in two items, each with another host's line, is both hosts' own:
    // each needs its session record.
    let named = || second(accepted(3, 25, &other));
    let mut both = named();
    both.push(both[1].clone().by(Some(OTHER)));
    assert_eq!(word("third", both.clone()), AUTHOR_IS_JUDGE);
    both.push(session(24, "twin").second().by(Some(OTHER)));
    assert_eq!(word("third", both.clone()), None);
    for judge in ["second", "twin"] {
        assert_eq!(word(judge, both.clone()), AUTHOR_IS_JUDGE, "{judge}");
    }

    // An unsigned one of the content shows no host; beside a signed one of the
    // same attempt it adds nothing.
    let mut unsigned = second(accepted(3, 25, TREE).by(None));
    assert_eq!(word("third", unsigned.clone()), None);
    unsigned.remove(1);
    assert_eq!(word("third", unsigned), AUTHOR_IS_JUDGE);

    // The cited one is the last by its number, whatever the times say.
    assert_eq!(word("third", vec![accepted(0, 29, &other)]), None);
    for id in [1, 2] {
        let replaced = vec![accepted(id, 20, &other)];
        assert_eq!(word("third", replaced), AUTHOR_IS_JUDGE, "{id}");
    }
}

/// How an act names the records it cites.
#[test]
fn author_evidence_is_held_to_its_form() {
    let c = judged();
    let (whole, pins) = made(&c, None);
    let tree = c.tree.as_ref();
    let read = |b: &Json, pins: &Pins| delegated_change::read(b, pins, tree);
    assert!(read(&whole, &pins).is_ok());

    let mut malformed: Vec<(&str, Json)> = Vec::new();
    for member in ["attestation", "claim"] {
        let mut b = whole.clone();
        b["evidence"][ACCEPTANCE]
            .as_object_mut()
            .unwrap()
            .remove(member);
        malformed.push((member, b));
    }
    for (name, member) in [
        ("another's claim", "claim"),
        ("another's record", "record"),
        ("another's attestation", "attestation"),
    ] {
        let mut b = whole.clone();
        b["evidence"][ACCEPTANCE][member] = whole["evidence"][JUDGE][member].clone();
        malformed.push((name, b));
    }
    // A claim of the same record that the attestation does not name.
    let mut claimed = whole.clone();
    let claim = unhex(&whole["evidence"][JUDGE]["claim"]);
    let claim = cbor::decode(&claim).unwrap();
    let mut members = claim.as_map().unwrap().clone();
    members.insert("submitted_by".into(), Value::text("another"));
    let claim = cbor::encode(&Value::Map(members));
    claimed["evidence"][JUDGE]["claim"] = json!(hex::encode(claim));
    malformed.push(("a claim the attestation does not name", claimed));
    let mut twice = whole.clone();
    let again = twice["evidence"][JUDGE].clone();
    twice["evidence"].as_array_mut().unwrap().push(again);
    malformed.push(("an attestation in two items", twice));
    let mut unnamed = whole.clone();
    unnamed["evidence"][SESSION] = item(&c.records[SESSION].line, true).0;
    malformed.push(("an attestation no id names", unnamed));
    // No spec defines a record that a cell produces, so its form is none yet.
    let mut cells = whole.clone();
    let m = cells["evidence"][JUDGE].as_object_mut().unwrap();
    m.remove("host");
    m.insert("issuer".into(), json!({}));
    malformed.push(("a record by the issuer", cells));
    for (name, b) in malformed {
        assert_eq!(read(&b, &pins), Err(MALFORMED), "{name}");
    }

    // An id that no item has is a record the act rests on and nobody can read.
    let cited = |i: usize| item(&c.records[i].line, true).1;
    let (b, pins) = made(
        &c,
        Some(vec![cited(ACCEPTANCE), cited(JUDGE), "a".repeat(64)]),
    );
    assert_eq!(read(&b, &pins).unwrap().refusal(), AUTHOR_IS_JUDGE);

    // A record whose signature line does not read is unsigned.
    for i in [SESSION, ACCEPTANCE, JUDGE] {
        let (mut b, pins) = made(&c, None);
        b["evidence"][i]["host"] = json!("");
        assert_eq!(read(&b, &pins).unwrap().refusal(), AUTHOR_IS_JUDGE);
    }

    // Without the two members an item is no record the act cites, so the id it
    // was for has none.
    let (mut b, pins) = made(&c, None);
    b["evidence"][JUDGE] = item(&c.records[JUDGE].line, false).0;
    assert_eq!(read(&b, &pins).unwrap().refusal(), AUTHOR_IS_JUDGE);

    // A host's signature for a segment is none for a record.
    let (mut b, pins) = made(&c, None);
    let signed = HostSignatureLine::sign(
        &delegated_bundle::signer(OTHER),
        HostDomain::RunRecordSegment,
        OTHER,
        &c.records[JUDGE].line.bytes(),
        None,
    );
    b["evidence"][JUDGE]["host"] = json!(hex::encode(signed.unwrap().to_bytes()));
    assert_eq!(read(&b, &pins).unwrap().refusal(), AUTHOR_IS_JUDGE);

    // Two cited acceptances do not say which one the act rests on.
    let two = with(|c| {
        second_author(c, "accepted");
        c.records.last_mut().unwrap().cited = true;
    });
    assert_eq!(answer(&two).refusal(), AUTHOR_IS_JUDGE);

    // A record that is not one of the three may be anything an author wrote.
    let other = with(|c| {
        let line = Line::new("something-else", 26, json!({}));
        c.records.push(uncited(line));
    });
    assert_eq!(answer(&other).refusal(), AUTHOR_IS_JUDGE);
}

/// Until the head is recomputed from the delivered commit, no completion passes,
/// whatever its records show.
#[test]
fn author_of_a_completion_is_not_read_yet() {
    let c = with(|c| c.kind = "spec.complete");
    assert_eq!(answer(&c).refusal(), Some("delegation-not-admitted"));
}

#[test]
fn limits_are_checked_or_named_as_the_cells() {
    let limited = |limits: &[&'static str]| with(|c| c.limits = limits.to_vec());
    // The judge works on the author's host.
    let j = answer(&limited(&["critical"]));
    assert_eq!((j.refusal(), j.cell_only), (AUTHOR_IS_JUDGE, vec![]));
    let mut apart = limited(&["critical"]);
    apart.records[JUDGE].line.signed = Some(OTHER);
    assert_eq!(answer(&apart).refusal(), None);
    // Each author's host counts.
    second_author(&mut apart, "accepted");
    for r in &mut apart.records {
        if r.line.attempt == 2 {
            r.line.signed = Some(OTHER);
        }
    }
    assert_eq!(answer(&apart).refusal(), AUTHOR_IS_JUDGE);

    for limits in [vec!["cap"], vec!["distinct"], vec!["cap", "distinct"]] {
        let j = answer(&limited(&limits));
        assert_eq!((j.refusal(), j.cell_only), (None, limits));
    }
    // It stands beside a refusal too.
    let mut own = limited(&["distinct"]);
    own.records[JUDGE].line = judge_in(&own, "no-findings", "writer");
    let j = answer(&own);
    assert_eq!(
        (j.refusal(), j.cell_only),
        (AUTHOR_IS_JUDGE, vec!["distinct"])
    );
}

/// A ratification has no judge, so nothing could keep `critical`.
#[test]
fn limits_of_a_ratification_refuse_for_critical_alone() {
    let ratify = |limits: &[&'static str]| {
        with(|c| {
            c.kind = "spec.ratify";
            c.records.clear();
            c.limits = limits.to_vec();
        })
    };
    assert_eq!(answer(&ratify(&[])).refusal(), None);
    assert_eq!(answer(&ratify(&["cap", "distinct"])).refusal(), None);
    let j = answer(&ratify(&["critical"]));
    assert_eq!(j.refusal(), Some("delegation-not-admitted"));
}
