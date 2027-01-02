//! Spec 172 section 3.6.1: a policy link's exact form, and the disclosure
//! record rebuilt from links. The vectors are the platform's, byte for byte.

use serde_json::Value as Json;
use statecraft_envelope::cbor::{decode, encode};
use statecraft_envelope::hash::Hash;
use statecraft_envelope::human_act::Act;
use statecraft_envelope::passkey;
use statecraft_envelope::policy_link::{Link, LinkRefusal, Standing, disclosure};
use statecraft_envelope::value::Value;

const LATENCY: &str = include_str!("vectors/policy-latency-v1.json");
const DISCLOSURE: &str = include_str!("vectors/policy-disclosure-v1.json");
const PRESET: &str = include_str!("vectors/policy-preset-v2.json");
const COMMIT_ACTS: &str = include_str!("vectors/commit-acts-v1.json");

fn vector(text: &str) -> Json {
    serde_json::from_str(text).unwrap()
}

fn unhex(v: &Json) -> Vec<u8> {
    hex::decode(v.as_str().unwrap()).unwrap()
}

fn link(v: &Json) -> Link {
    Link::decode(&unhex(v)).unwrap()
}

fn t(s: &str) -> Value {
    Value::text(s)
}

fn map(members: &[(&str, Value)]) -> Value {
    members
        .iter()
        .fold(Value::map(), |m, (k, v)| m.with(k, v.clone()).unwrap())
}

fn int(n: i64) -> Value {
    Value::int(n).unwrap()
}

/// A mode naming `agent-1` under delegation `d1`, with `terms`.
fn delegate(terms: &[(&str, Value)]) -> Value {
    let mut all = vec![
        ("delegate", t("agent-1")),
        ("delegation", t(&"d1".repeat(32))),
    ];
    all.extend_from_slice(terms);
    map(&all)
}

/// A tenant link's members.
fn tenant(version: i64, previous: Option<&Link>, modes: &[(&str, Value)]) -> Value {
    map(&[
        ("version", int(version)),
        ("tenant", t("tenant-a")),
        (
            "previous",
            previous.map_or(Value::Null, |p| t(&p.digest.to_hex())),
        ),
        ("modes", map(modes)),
    ])
}

/// The first override of repository `id` over `over`.
fn override_of(id: &str, over: &Link, modes: &[(&str, Value)]) -> Value {
    tenant(1, None, modes)
        .with("repository", t(&id.repeat(32)))
        .unwrap()
        .with("over", t(&over.digest.to_hex()))
        .unwrap()
}

fn read(v: &Value) -> Link {
    Link::decode(&encode(v)).unwrap()
}

fn refusal(v: &Value) -> LinkRefusal {
    Link::decode(&encode(v)).unwrap_err()
}

/// The record's items as `(scope, kind, change)`, each rendered as JSON.
fn items(record: &[u8]) -> Vec<(String, String, String)> {
    let v = decode(record).unwrap();
    let list = v.as_map().unwrap()["items"].as_array().unwrap().to_vec();
    list.iter()
        .map(|i| {
            let m = i.as_map().unwrap();
            assert_eq!(m.len(), 3);
            (
                m["scope"].to_json().to_string(),
                m["kind"].as_text().unwrap().to_string(),
                m["change"].to_json().to_string(),
            )
        })
        .collect()
}

#[test]
fn the_vectors_are_the_platforms_files() {
    for (text, digest) in [
        (
            LATENCY,
            "17cd607b520e54f8dde1a951c6d3bb95af1a6562be794b66fc69ec429b00028d",
        ),
        (
            DISCLOSURE,
            "149713e3059c0dd9e6fd6d5d4cf9533803c52d1b66ce0695a4c9bc75eb700e32",
        ),
        (
            PRESET,
            "6b4bd4d8be4a96b2a4d33d8e14194daa856662e98c88be0b89d6acba48e5c815",
        ),
    ] {
        assert_eq!(
            statecraft_envelope::hash::sha256_hex(text.as_bytes()),
            digest
        );
    }
}

#[test]
fn the_latency_vectors_link_is_read_and_each_refused_link_names_its_word() {
    let v = vector(LATENCY);
    let accepted = link(&v["accepted"]["bytes"]);
    assert_eq!(accepted.digest.to_hex(), v["accepted"]["digest"]);
    let refused = v["refused"].as_array().unwrap();
    assert!(!refused.is_empty());
    for case in refused {
        let got = Link::decode(&unhex(&case["bytes"])).unwrap_err();
        assert_eq!(got.word(), case["refusal"], "{}", case["name"]);
    }
}

#[test]
fn both_vectors_records_are_rebuilt_byte_for_byte() {
    for text in [LATENCY, DISCLOSURE] {
        let v = vector(text);
        // The latency vector nests its case; the disclosure vector is one.
        let case = v.get("disclosure").unwrap_or(&v);
        let (old, new) = (
            link(&case["in"]["tenant_in_force"]),
            link(&case["in"]["new"]),
        );
        let standing = Standing {
            tenant: Some(&old),
            overrides: vec![],
        };
        let record = disclosure(&standing, &new).unwrap();
        assert_eq!(hex::encode(&record), case["out"]["record"]);
        assert_eq!(Hash::of(&record).to_hex(), case["out"]["digest"]);
    }
}

/// A link names preset version 1 or 2, in any order in a chain, and the exact
/// reset may name either; any other version refuses the link whole.
#[test]
fn both_preset_versions_are_read_and_any_other_is_refused() {
    let v = vector(PRESET);
    let read_whole = |l: &Json| {
        let read = link(&l["bytes"]);
        assert_eq!(read.digest.to_hex(), l["digest"]);
        read
    };
    let balanced = read_whole(&v["balanced_v2"]);
    assert_eq!(balanced.latency.len(), 7);
    assert!(!balanced.is_strict_reset());
    for version in ["v1", "v2"] {
        let reset = read_whole(&v["strict_reset"][version]);
        assert!(reset.is_strict_reset(), "{version}");
    }
    let chain: Vec<Link> = v["chain"]
        .as_array()
        .unwrap()
        .iter()
        .map(read_whole)
        .collect();
    assert_eq!(chain.len(), 3);
    for pair in chain.windows(2) {
        assert_eq!(pair[1].previous, Some(pair[0].digest));
    }
    let refused = v["refused"].as_array().unwrap();
    assert_eq!(refused.len(), 3);
    for case in refused {
        let got = Link::decode(&unhex(&case["bytes"])).unwrap_err();
        assert_eq!(got.word(), case["refusal"], "{}", case["preset_version"]);
    }
}

/// Between two versions of one preset the record names the limits that are
/// given up and never the version.
#[test]
fn a_change_of_preset_version_alone_discloses_nothing() {
    let v = vector(PRESET);
    let record = |case: &Json| {
        let in_force = link(&case["in_force"]);
        let standing = Standing {
            tenant: Some(&in_force),
            overrides: vec![],
        };
        disclosure(&standing, &link(&case["new"]))
    };
    let (up, down) = (&v["disclosure"]["up"], &v["disclosure"]["down"]);
    assert_eq!(up["record"], Json::Null);
    assert!(record(up).is_none());
    let given_up = record(down).unwrap();
    assert_eq!(hex::encode(&given_up), down["record"]);
    assert_eq!(Hash::of(&given_up).to_hex(), down["digest"]);
    assert_eq!(items(&given_up).len(), 7);
}

#[test]
fn a_link_outside_the_form_is_refused_whole() {
    let good = tenant(1, None, &[("run.decide", t("owner"))]);
    let first = read(&good);
    let bad = LinkRefusal::Malformed;
    let with = |k: &str, v: Value| {
        let mut m = good.as_map().unwrap().clone();
        m.insert(k.into(), v);
        Value::Map(m)
    };
    let modes = |kind: &str, v: Value| tenant(1, None, &[(kind, v)]);
    let preset = |name: &str, version: i64| {
        with(
            "preset",
            map(&[("name", t(name)), ("version", int(version))]),
        )
    };
    let cases: Vec<(&str, Value, LinkRefusal)> = vec![
        ("an unknown member", with("note", t("x")), bad),
        ("version zero", with("version", int(0)), bad),
        (
            "a first link that replaces one",
            with("previous", t(&"ab".repeat(32))),
            bad,
        ),
        (
            "a later link that replaces none",
            with("version", int(2)),
            bad,
        ),
        ("no tenant", with("tenant", t("")), bad),
        ("a tenant with a space", with("tenant", t("a b")), bad),
        ("an unknown preset", preset("loose", 1), bad),
        ("another preset version", preset("strict", 3), bad),
        (
            "an override without its tenant link",
            with("repository", t(&"11".repeat(32))),
            bad,
        ),
        ("an empty latency", with("latency", Value::map()), bad),
        ("an unknown mode", modes("run.decide", t("anyone")), bad),
        (
            "a cap of none",
            modes("run.decide", delegate(&[("cap", int(0))])),
            bad,
        ),
        (
            "a written false",
            modes("run.decide", delegate(&[("distinct", Value::Bool(false))])),
            bad,
        ),
        (
            "an unknown term",
            modes("run.decide", delegate(&[("until", int(1))])),
            bad,
        ),
        (
            "an unknown kind",
            modes("run.undo", t("owner")),
            LinkRefusal::KindUnknown,
        ),
        (
            "a recorded decision",
            modes("run.decide", t("recorded")),
            LinkRefusal::RecordedNotAdmitted,
        ),
    ];
    for (name, link, word) in cases {
        assert_eq!(refusal(&link), word, "{name}");
    }
    // The floor and the kinds never delegated.
    for kind in [
        "policy.set",
        "policy.reset",
        "repository.authority",
        "delegation.grant",
        "delegation.revoke",
        "role.grant",
        "principal.suspend",
        "principal.resume",
        "admission.set",
        "change.hold",
        "change.land",
        "host.hub-allow",
        "host.key-enrol",
        "host.key-revoke",
    ] {
        assert!(
            Link::decode(&encode(&modes(kind, t("owner")))).is_ok(),
            "{kind}"
        );
        for mode in [delegate(&[]), t("recorded")] {
            assert_eq!(
                refusal(&modes(kind, mode)),
                LinkRefusal::FloorNotOwner,
                "{kind}"
            );
        }
    }
    // Trailing bytes are no link.
    let mut long = encode(&good);
    long.push(0);
    assert_eq!(Link::decode(&long).unwrap_err(), bad);
    assert_eq!(first.digest, Hash::of(&encode(&good)));
}

#[test]
fn a_change_that_only_tightens_builds_no_record() {
    let old = read(&tenant(
        1,
        None,
        &[
            ("run.decide", delegate(&[("cap", int(5))])),
            ("review.hold", delegate(&[])),
            ("spec.complete", delegate(&[])),
        ],
    ));
    let new = read(&tenant(
        2,
        Some(&old),
        &[
            (
                "run.decide",
                delegate(&[
                    ("cap", int(4)),
                    ("critical", Value::Bool(true)),
                    ("distinct", Value::Bool(true)),
                ]),
            ),
            ("review.hold", t("owner")),
        ],
    ));
    let standing = Standing {
        tenant: Some(&old),
        overrides: vec![],
    };
    assert_eq!(disclosure(&standing, &new), None);
    // A first link that names every kind the owner's gives nothing up.
    let first = read(&tenant(1, None, &[("run.decide", t("owner"))]));
    assert_eq!(disclosure(&Standing::default(), &first), None);
}

#[test]
fn a_first_link_is_compared_with_the_owner_taking_everything() {
    let first = read(&tenant(1, None, &[("run.decide", delegate(&[]))]));
    let record = disclosure(&Standing::default(), &first).unwrap();
    let m = decode(&record).unwrap();
    let m = m.as_map().unwrap();
    assert_eq!(m["previous"], map(&[("tenant", Value::Null)]));
    let got = items(&record);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].1, "run.decide");
    assert!(got[0].2.contains(r#""from":"owner""#), "{}", got[0].2);
}

#[test]
fn a_new_tenant_link_lists_the_overrides_it_leaves_behind() {
    let old = read(&tenant(1, None, &[("run.decide", delegate(&[]))]));
    // Repository 22 holds the kind for its owner; repository 11 does too but
    // over another tenant link, so it is not in force.
    let kept = read(&override_of("22", &old, &[("run.decide", t("owner"))]));
    let stale = read(&override_of("11", &kept, &[("run.decide", t("owner"))]));
    let new = read(&tenant(2, Some(&old), &[("run.decide", delegate(&[]))]));
    let standing = Standing {
        tenant: Some(&old),
        overrides: vec![&stale, &kept],
    };
    let got = items(&disclosure(&standing, &new).unwrap());
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].0,
        format!(r#"{{"left_behind":"{}"}}"#, "22".repeat(32))
    );
}

#[test]
fn an_override_is_compared_with_what_the_repository_had() {
    let tenant_link = read(&tenant(1, None, &[("run.decide", delegate(&[]))]));
    let first = read(&override_of(
        "22",
        &tenant_link,
        &[("run.decide", t("owner")), ("call.allow", t("owner"))],
    ));
    // The next override no longer names run.decide, which falls back to the
    // tenant's delegate.
    let next = tenant(2, Some(&first), &[("call.allow", t("owner"))])
        .with("repository", t(&"22".repeat(32)))
        .unwrap()
        .with("over", t(&tenant_link.digest.to_hex()))
        .unwrap();
    let next = read(&next);
    let standing = Standing {
        tenant: Some(&tenant_link),
        overrides: vec![&first],
    };
    let record = disclosure(&standing, &next).unwrap();
    let got = items(&record);
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].0,
        format!(r#"{{"repository":"{}"}}"#, "22".repeat(32))
    );
    let v = decode(&record).unwrap();
    let previous = v.as_map().unwrap()["previous"].as_map().unwrap().clone();
    assert_eq!(
        previous["override"],
        map(&[
            ("repository", t(&"22".repeat(32))),
            ("digest", t(&first.digest.to_hex())),
        ])
    );
    // A first override that only takes the kind back gives nothing up.
    let standing = Standing {
        tenant: Some(&tenant_link),
        overrides: vec![],
    };
    assert_eq!(disclosure(&standing, &first), None);
}

#[test]
fn a_latency_target_moved_later_is_listed_and_one_added_is_not() {
    let entry = |limit: i64, targets: &[Value]| {
        map(&[(
            "run.decide",
            map(&[
                ("limit", int(limit)),
                ("targets", Value::Array(targets.to_vec())),
            ]),
        )])
    };
    let modes = [("run.decide", t("owner"))];
    let owner = |sub: &str| map(&[("owner", t(sub))]);
    let old = read(
        &tenant(1, None, &modes)
            .with("latency", entry(600, &[t("owners"), owner("s-1")]))
            .unwrap(),
    );
    let next = |latency: Value| {
        read(
            &tenant(2, Some(&old), &modes)
                .with("latency", latency)
                .unwrap(),
        )
    };
    let standing = Standing {
        tenant: Some(&old),
        overrides: vec![],
    };
    let listed = |l: Value| disclosure(&standing, &next(l)).map(|r| items(&r).len());
    let both = [t("owners"), owner("s-1")];
    assert_eq!(listed(entry(600, &both)), None);
    assert_eq!(listed(entry(60, &both)), None);
    assert_eq!(
        listed(entry(600, &[t("owners"), owner("s-1"), owner("s-2")])),
        None
    );
    assert_eq!(listed(entry(601, &both)), Some(1));
    assert_eq!(listed(entry(600, &[t("owners")])), Some(1));
    assert_eq!(listed(entry(60, &[owner("s-1"), t("owners")])), Some(1));
}

#[test]
fn the_reset_link_is_exactly_strict() {
    let kinds = [
        "call.allow",
        "call.deny",
        "delegation.grant",
        "delegation.revoke",
        "host.update",
        "policy.reset",
        "policy.set",
        "principal.resume",
        "principal.suspend",
        "register.entry",
        "repository.authority",
        "repository.halt",
        "repository.resume",
        "review.decide",
        "review.exception",
        "review.hold",
        "role.grant",
        "run.decide",
        "run.dispatch",
        "run.take-over",
        "spec.complete",
        "spec.ratify",
    ];
    let all: Vec<(&str, Value)> = kinds.iter().map(|k| (*k, t("owner"))).collect();
    let strict = |modes: &[(&str, Value)]| {
        tenant(1, None, modes)
            .with("preset", map(&[("name", t("strict")), ("version", int(1))]))
            .unwrap()
    };
    assert!(read(&strict(&all)).is_strict_reset());
    assert!(!read(&strict(&all[1..])).is_strict_reset());
    assert!(!read(&tenant(1, None, &all)).is_strict_reset());
    // A kind no preset names is none of a reset's, added or in another's place.
    for late in [
        "admission.set",
        "change.hold",
        "change.land",
        "host.hub-allow",
        "host.key-enrol",
        "host.key-revoke",
    ] {
        let mut named = all.clone();
        named.push((late, t("owner")));
        assert!(!read(&strict(&named)).is_strict_reset(), "{late}");
        named.remove(0);
        assert!(!read(&strict(&named)).is_strict_reset(), "{late}");
    }
}

/// The platform's acts of the two kinds on a commit: each reads, its id and
/// challenge are the ones it states, and a link may leave its kind to the owner
/// and to nobody else.
#[test]
fn a_link_names_the_kinds_of_the_shared_commit_acts() {
    use sha2::{Digest, Sha256};
    assert_eq!(
        hex::encode(Sha256::digest(COMMIT_ACTS)),
        "d36ebb0b0d28e2edcacf1f39434e11505697881c310107fbdd586011c537fd5c"
    );
    let mut kinds = Vec::new();
    for stated in vector(COMMIT_ACTS)["acts"].as_array().unwrap() {
        let act = Act::parse(&unhex(&stated["act_bytes"])).unwrap();
        assert_eq!(act.kind, stated["kind"].as_str().unwrap());
        assert_eq!(act.id.to_hex(), stated["act_id"].as_str().unwrap());
        let challenge = hex::encode(passkey::challenge(&act.bytes));
        assert_eq!(challenge, stated["challenge"].as_str().unwrap());
        assert_eq!(act.subject, Value::from_json(&stated["subject"]).unwrap());
        read(&tenant(1, None, &[(&act.kind, t("owner"))]));
        for mode in [delegate(&[]), t("recorded")] {
            let link = tenant(1, None, &[(&act.kind, mode)]);
            assert_eq!(refusal(&link), LinkRefusal::FloorNotOwner, "{}", act.kind);
        }
        kinds.push(act.kind);
    }
    assert_eq!(kinds, ["change.land", "change.hold", "change.hold"]);
}
