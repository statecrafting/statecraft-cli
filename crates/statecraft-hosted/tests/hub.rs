//! Spec 121's hub client, against a scripted cell on a loopback port: the
//! heartbeat that registers and reports, the ack route, retirement, and the
//! host's credential store under a named directory.

mod support;

use serde_json::json;
use statecraft_hosted::credential::{Credential, Store};
use statecraft_hosted::http::Http;
use statecraft_hosted::hub::{self, Acked, Outcome};
use statecraft_hosted::{Error, Origin};
use support::cell::{Cell, json as answer};

const HOST: &str = "0b9f6c1e-3d2a-4c5b-8e7f-1a2b3c4d5e6f";
const DELIVERY: &str = "7d1e2f3a-4b5c-4d6e-8f70-112233445566";
const EPOCH: &str = "00112233445566778899aabbccddeeff";
const TOKEN: &str = "access-token-secret-value";

fn credential(origin: &str) -> Credential {
    serde_json::from_value(json!({
        "origin": origin,
        "accessToken": TOKEN,
        "expiresIn": 3600,
        "issuedAt": 1,
        "scope": hub::HOST_SCOPE,
    }))
    .unwrap()
}

fn ack_body() -> serde_json::Value {
    json!({
        "serverTime": 1_700_000_000_000u64,
        "storeEpoch": EPOCH,
        "directives": { "paused": true, "laneLimit": 2, "quotaLimits": { "lanes.live": 1.0 } },
        "generation": 7,
        "setBy": null,
        "deliveries": [{
            "deliveryId": DELIVERY,
            "kind": "statecraft/relayed-act/v1",
            "body": { "actId": "00" },
            "created": 1,
            "expires": 2,
        }],
    })
}

#[test]
fn a_heartbeat_posts_the_body_with_the_bearer_and_reads_the_acknowledgement() {
    let cell = Cell::start(Box::new(|_, _, _| answer(200, ack_body())));
    let origin = Origin::parse(&cell.origin).unwrap();
    let body = json!({ "label": "mac", "heartbeatSecs": 15, "acked": [] });
    let ack = hub::heartbeat(
        &Http::new(),
        &origin,
        &credential(&cell.origin),
        HOST,
        &body,
    )
    .unwrap();
    assert_eq!(ack.store_epoch, EPOCH);
    assert_eq!(ack.generation, 7);
    assert!(ack.directives.paused);
    assert_eq!(ack.directives.lane_limit, Some(2));
    assert_eq!(ack.directives.quota_limits["lanes.live"], 1.0);
    assert_eq!(ack.deliveries.len(), 1);
    assert_eq!(ack.deliveries[0].delivery_id, DELIVERY);

    let reqs = cell.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].method, "POST");
    assert_eq!(reqs[0].path, format!("/api/hub/hosts/{HOST}/heartbeat"));
    assert_eq!(
        reqs[0].header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    let sent: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    assert_eq!(sent, body);
}

#[test]
fn a_heartbeat_for_another_persons_host_is_refused_and_no_token_is_shown() {
    let cell = Cell::start(Box::new(|_, _, _| {
        answer(404, json!({"error": "not found"}))
    }));
    let origin = Origin::parse(&cell.origin).unwrap();
    let e = hub::heartbeat(
        &Http::new(),
        &origin,
        &credential(&cell.origin),
        HOST,
        &json!({}),
    )
    .unwrap_err();
    assert!(matches!(e, Error::Refused(_)), "{e:?}");
    assert!(!e.to_string().contains(TOKEN));
    assert!(!format!("{e:?}").contains(TOKEN));
}

#[test]
fn a_heartbeat_with_no_valid_session_asks_for_a_login() {
    let cell = Cell::start(Box::new(|_, _, _| answer(401, json!({}))));
    let origin = Origin::parse(&cell.origin).unwrap();
    let e = hub::heartbeat(
        &Http::new(),
        &origin,
        &credential(&cell.origin),
        HOST,
        &json!({}),
    )
    .unwrap_err();
    assert!(matches!(e, Error::LoginRequired(_)), "{e:?}");
}

#[test]
fn a_malformed_store_epoch_is_refused() {
    let cell = Cell::start(Box::new(|_, _, _| {
        let mut b = ack_body();
        b["storeEpoch"] = json!("NOT-HEX");
        answer(200, b)
    }));
    let origin = Origin::parse(&cell.origin).unwrap();
    let e = hub::heartbeat(
        &Http::new(),
        &origin,
        &credential(&cell.origin),
        HOST,
        &json!({}),
    )
    .unwrap_err();
    assert!(e.to_string().contains("storeEpoch"), "{e}");
}

#[test]
fn an_id_that_is_not_a_uuid_is_never_placed_in_a_path() {
    let cell = Cell::start(Box::new(|_, _, _| answer(200, ack_body())));
    let origin = Origin::parse(&cell.origin).unwrap();
    let c = credential(&cell.origin);
    let http = Http::new();
    for id in ["../x", "", "0b9f6c1e-3d2a-4c5b-8e7f-1a2b3c4d5e6f/../retire"] {
        assert!(hub::heartbeat(&http, &origin, &c, id, &json!({})).is_err());
        assert!(hub::retire(&http, &origin, &c, id).is_err());
    }
    let bad = Acked::new("not-a-uuid", Outcome::Ok, "");
    assert!(hub::ack(&http, &origin, &c, HOST, &bad).is_err());
    assert!(cell.requests().is_empty());
}

#[test]
fn the_ack_route_carries_the_outcome_and_one_reason_word() {
    let cell = Cell::start(Box::new(|_, _, _| answer(200, json!({}))));
    let origin = Origin::parse(&cell.origin).unwrap();
    let c = credential(&cell.origin);
    let refused = Acked::new(DELIVERY, Outcome::Refused, "dispatch-not-admitted");
    hub::ack(&Http::new(), &origin, &c, HOST, &refused).unwrap();
    let ok = Acked::new(DELIVERY, Outcome::Ok, "ignored");
    hub::ack(&Http::new(), &origin, &c, HOST, &ok).unwrap();
    let reqs = cell.requests();
    assert_eq!(
        reqs[0].path,
        format!("/api/hub/hosts/{HOST}/deliveries/{DELIVERY}/ack")
    );
    let first: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    assert_eq!(
        first,
        json!({"outcome": "refused", "reason": "dispatch-not-admitted"})
    );
    let second: serde_json::Value = serde_json::from_slice(&reqs[1].body).unwrap();
    assert_eq!(second, json!({"outcome": "ok"}));
}

#[test]
fn a_reason_that_is_not_one_word_is_never_sent() {
    for text in ["has space", "Upper", "", &"x".repeat(65), "line\nbreak"] {
        let a = Acked::new(DELIVERY, Outcome::Failed, text);
        assert_eq!(a.reason.as_deref(), Some("invalid-reason"), "{text:?}");
    }
    let a = Acked::new(DELIVERY, Outcome::Refused, "act-replayed");
    let wire = serde_json::to_value(&a).unwrap();
    assert_eq!(
        wire,
        json!({"deliveryId": DELIVERY, "outcome": "refused", "reason": "act-replayed"})
    );
    let ok = serde_json::to_value(Acked::new(DELIVERY, Outcome::Ok, "x")).unwrap();
    assert_eq!(ok, json!({"deliveryId": DELIVERY, "outcome": "ok"}));
}

#[test]
fn retire_posts_to_the_hosts_retire_route() {
    let cell = Cell::start(Box::new(|_, _, _| answer(200, json!({}))));
    let origin = Origin::parse(&cell.origin).unwrap();
    hub::retire(&Http::new(), &origin, &credential(&cell.origin), HOST).unwrap();
    let reqs = cell.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].path, format!("/api/hub/hosts/{HOST}/retire"));
    assert_eq!(reqs[0].method, "POST");
}

#[test]
fn a_store_at_a_named_directory_keeps_a_credential_there_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let hub_dir = dir.path().join("credentials").join("hub");
    let store = Store::at(&hub_dir);
    let origin = Origin::parse("https://cell.example").unwrap();
    store
        .save(&origin, &credential("https://cell.example"))
        .unwrap();
    let path = store.path(&origin);
    assert_eq!(path.parent().unwrap(), hub_dir);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(store.load(&origin).unwrap().is_some());
    // A project's store under a product home does not see it.
    assert!(Store::new(dir.path()).load(&origin).unwrap().is_none());
}
