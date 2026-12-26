//! Spec 155's V-1 for the client crate: what a cell's answer to a
//! registration is read as, against a scripted cell on a loopback port.

mod support;

use serde_json::{Value, json};
use statecraft_hosted::api::{self, Subject};
use statecraft_hosted::credential::Credential;
use statecraft_hosted::http::Http;
use statecraft_hosted::registration::{Class, Unregistered};
use statecraft_hosted::{Error, Origin};
use support::cell::{Answer, Cell, json as answer};

const REPO: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const ROUTE: &str = "POST /api/repositories/{id}/revisions";
/// Text a cell may put in a body that must never be shown.
const INNER: &str = "s3://bucket/internal-key";

/// Section 3.1's table, written out again: the status, the word, the class,
/// the exit and whether `detail` is passed on.
const LISTED: [(u16, &str, Class, i32, bool); 13] = [
    (
        422,
        "object-format-unsupported",
        Class::CallerInput,
        2,
        true,
    ),
    (422, "origin-required", Class::CallerInput, 2, true),
    (422, "commit-required", Class::CallerInput, 2, true),
    (422, "registration-invalid", Class::CallerInput, 2, true),
    (404, "not found", Class::NotFound, 2, false),
    (503, "no-cell", Class::Unavailable, 4, false),
    (503, "signing-unavailable", Class::Unavailable, 4, false),
    (503, "issuer-not-enrolled", Class::Unavailable, 4, false),
    (503, "issuer-refused", Class::Unavailable, 4, true),
    (503, "object-store-not-ready", Class::Unavailable, 4, false),
    (
        503,
        "object-store-unavailable",
        Class::Unavailable,
        4,
        false,
    ),
    (503, "store-unavailable", Class::Unavailable, 4, false),
    (500, "internal", Class::Internal, 4, false),
];

/// Register once against a cell that gives `reply`; the client's error, and
/// how many requests it sent.
fn register(reply: Answer) -> (Error, usize) {
    let (status, headers, body) = (reply.status, reply.headers, reply.body);
    let cell = Cell::start(Box::new(move |_, _, _| Answer {
        status,
        headers: headers.clone(),
        body: body.clone(),
    }));
    let origin = Origin::parse(&cell.origin).unwrap();
    let credential = Credential {
        origin: origin.as_str().to_string(),
        access_token: "access-secret-value".into(),
        refresh_token: None,
        expires_in: 600,
        issued_at: 0,
        scope: None,
    };
    let error = api::register_revision(
        &Http::new(),
        &origin,
        &credential,
        REPO,
        &Subject {
            format: "sha1",
            commit: "abc",
            tree: None,
            base: None,
        },
    )
    .unwrap_err();
    (error, cell.requests().len())
}

fn unregistered(reply: Answer) -> (Unregistered, i32, String) {
    let (error, sent) = register(reply);
    assert_eq!(sent, 1, "retried: {error}");
    let (exit, text) = (error.exit_code(), error.to_string());
    let Error::Unregistered(answer) = error else {
        panic!("{error:?}");
    };
    (*answer, exit, text)
}

fn raw(status: u16, body: &str) -> Answer {
    Answer {
        status,
        headers: vec![],
        body: body.as_bytes().to_vec(),
    }
}

#[test]
fn a_registration_refusal_passes_each_listed_word_through_with_its_class() {
    for (status, word, class, exit, detailed) in LISTED {
        let (answer, code, text) = unregistered(answer(
            status,
            json!({"error": word, "detail": "a judgement"}),
        ));
        assert_eq!(answer.status, status, "{word}");
        assert_eq!(code, exit, "{word}");
        let reason = answer.reason.unwrap();
        assert_eq!((reason.word, reason.class), (word, class));
        assert_eq!(reason.detail.is_some(), detailed, "{word}");
        assert!(
            text.contains(ROUTE) && text.contains(&status.to_string()),
            "{text}"
        );
        assert!(text.contains(word), "{text}");
        assert_eq!(text.contains("a judgement"), detailed, "{text}");
        assert_eq!(
            text.contains("may succeed later"),
            class == Class::Unavailable,
            "{text}"
        );
        assert_eq!(
            text.contains("the cell's operator must act"),
            [
                "signing-unavailable",
                "issuer-not-enrolled",
                "issuer-refused"
            ]
            .contains(&word),
            "{text}"
        );
        // Without a detail the word stands alone.
        let (bare, ..) = unregistered(self::answer(status, json!({"error": word})));
        assert_eq!(bare.reason.unwrap().detail, None, "{word}");
    }
}

#[test]
fn a_registration_refusal_recognises_a_word_only_under_its_own_status() {
    for (_, word, ..) in LISTED {
        for status in [400, 401, 403, 404, 409, 422, 500, 502, 503] {
            let listed = LISTED.iter().any(|(s, w, ..)| (*s, *w) == (status, word));
            let (answer, ..) = unregistered(answer(status, json!({"error": word})));
            assert_eq!(answer.reason.is_some(), listed, "{status} {word}");
        }
    }
}

#[test]
fn a_registration_refusal_without_a_listed_word_shows_only_its_status() {
    let quoted = |word: &str| json!({"error": word, "detail": INNER}).to_string();
    let mut bodies = vec![
        String::new(),
        INNER.to_string(),
        format!("[\"{INNER}\"]"),
        format!("\"{INNER}\""),
        json!({ "detail": INNER }).to_string(),
        json!({"error": {"word": INNER}}).to_string(),
        json!({"error": null, "detail": INNER}).to_string(),
        quoted(INNER),
    ];
    // Near misses: case, space, prefix.
    bodies.extend(
        [
            "No-Cell",
            " no-cell",
            "no-cell ",
            "no",
            "not-found",
            "Internal",
        ]
        .map(quoted),
    );
    // A cell before the closed list, and the words of other platform specs.
    bodies.extend(
        [
            "no cell",
            "object store not ready",
            "no issuer key; the cell cannot sign a registration",
            "delegation-scope",
            "delegation-invalid",
            "delegation-expired",
            "delegation-revoked",
            "host-request-invalid",
            "host-request-malformed",
            "host-request-replay-capacity",
            "body-too-large",
            "principal-kind-refused",
            "kind-role-mismatch",
            "delegation-not-admitted",
            "principal-suspended",
            "principal-revoked",
            "session-predates-generation",
        ]
        .map(quoted),
    );
    for body in &bodies {
        for (status, exit) in [(403, 2), (404, 2), (422, 2), (500, 4), (503, 4)] {
            let (answer, code, text) = unregistered(raw(status, body));
            assert_eq!(answer.reason, None, "{status} {body}");
            assert_eq!((answer.status, code), (status, exit), "{body}");
            // The text is the status's alone, whatever the body says.
            let (_, _, plain) = unregistered(raw(status, ""));
            assert_eq!(text, plain, "{body}");
        }
    }
}

#[test]
fn a_registration_refusal_keeps_the_word_and_drops_an_unfit_detail() {
    let detail = |detail: Value| {
        let (answer, _, text) = unregistered(answer(
            422,
            json!({"error": "registration-invalid", "detail": detail}),
        ));
        let reason = answer.reason.unwrap();
        assert_eq!(reason.word, "registration-invalid");
        assert_eq!(
            reason.detail.is_some(),
            text.contains("invalid: "),
            "{text}"
        );
        reason.detail
    };
    let longest = "x".repeat(512);
    assert_eq!(detail(json!(longest)), Some(longest));
    // The bound is in bytes, not characters.
    assert_eq!(detail(json!("é".repeat(256))), Some("é".repeat(256)));
    for unfit in [
        json!("x".repeat(513)),
        json!("é".repeat(257)),
        json!("two\nlines"),
        json!("\u{1b}[31mred"),
        json!("c1 \u{9b}"),
        json!("del \u{7f}"),
        json!({"nested": true}),
        json!(7),
        json!(null),
    ] {
        assert_eq!(detail(unfit.clone()), None, "{unfit}");
    }
}

#[test]
fn a_registration_refusal_reads_401_and_403_by_the_request_rules() {
    let (answer, exit, text) = unregistered(raw(401, INNER));
    assert!(
        matches!(answer.error, Error::LoginRequired(_)),
        "{answer:?}"
    );
    assert_eq!((answer.status, answer.reason, exit), (401, None, 2));
    assert!(text.starts_with("log in to "), "{text}");
    let (answer, exit, _) = unregistered(Answer {
        status: 403,
        headers: vec![(
            "WWW-Authenticate".into(),
            "Bearer error=\"insufficient_scope\", scope=\"statecraft:submit\"".into(),
        )],
        body: b"{}".to_vec(),
    });
    assert_eq!(
        answer.error,
        Error::InsufficientScope("statecraft:submit".into())
    );
    assert_eq!((answer.status, answer.reason, exit), (403, None, 2));
}
