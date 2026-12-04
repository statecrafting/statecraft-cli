//! Spec 082 sections 3.3 and 3.4: a judge's final message is read into
//! exactly one of three verdicts, and what is not a well-formed reading is
//! `no-verdict`, named.

use statecraft_review::verdict::{
    FINDINGS_LIMIT, Independence, Party, Reason, SUMMARY_LIMIT, SessionEnd, Severity, Verdict,
    Word, finding_id, independence, of_session, read,
};

fn fenced(json: &str) -> String {
    format!("I read the candidate.\n\n```json\n{json}\n```\n")
}

fn no_verdict(v: &Verdict, reason: Reason) {
    assert_eq!(v.verdict, Word::NoVerdict, "{v:?}");
    assert_eq!(v.reason, Some(reason), "{v:?}");
    assert!(v.findings.is_empty());
}

#[test]
fn a_block_that_says_no_findings_and_lists_none_is_no_findings() {
    for block in [
        r#"{"verdict":"no-findings"}"#,
        r#"{"verdict":"no-findings","findings":[]}"#,
    ] {
        let v = read(Some(&fenced(block)));
        assert_eq!(v.verdict, Word::NoFindings);
        assert_eq!(v.reason, None);
    }
}

#[test]
fn a_findings_block_keeps_each_finding_with_its_spec_068_id() {
    let v = read(Some(&fenced(
        r#"{"verdict":"findings","findings":[{"path":"crates/x/src/a.rs","line":118,"severity":"medium","summary":"the bound is off by one"},{"path":"README.md","line":null,"severity":"low","summary":"typo"}]}"#,
    )));
    assert_eq!(v.verdict, Word::Findings);
    assert_eq!(v.findings.len(), 2);
    assert_eq!(v.findings[0].severity, Severity::Medium);
    assert_eq!(v.findings[0].line, Some(118));
    assert_eq!(
        v.findings[0].id,
        finding_id("crates/x/src/a.rs", Some(118), "the bound is off by one")
    );
    assert_eq!(v.findings[0].id.len(), 12);
    assert_eq!(v.findings[1].line, None);
    // A null line is written as the empty string in the id's material.
    assert_ne!(
        finding_id("README.md", None, "typo"),
        finding_id("README.md", Some(1), "typo")
    );
}

/// Section 3.13: "no findings" in prose with no JSON block is `malformed`.
#[test]
fn prose_that_says_no_findings_without_a_block_is_no_verdict_malformed() {
    no_verdict(
        &read(Some("I looked carefully. There are no findings.")),
        Reason::Malformed,
    );
}

#[test]
fn a_session_that_ended_without_a_final_message_is_missing() {
    no_verdict(&read(None), Reason::Missing);
}

#[test]
fn every_malformed_shape_is_no_verdict_and_never_no_findings() {
    for message in [
        fenced("not json"),
        fenced(r#"["no-findings"]"#),
        fenced(r#"{"verdict":"pass"}"#),
        fenced(r#"{"findings":[]}"#),
        // A list that contradicts the word, both ways.
        fenced(r#"{"verdict":"no-findings","findings":[{"path":"a","summary":"b"}]}"#),
        fenced(r#"{"verdict":"findings","findings":[]}"#),
        fenced(r#"{"verdict":"findings"}"#),
        fenced(r#"{"verdict":"findings","findings":"many"}"#),
        // A finding without a path or a summary.
        fenced(r#"{"verdict":"findings","findings":[{"summary":"b"}]}"#),
        fenced(r#"{"verdict":"findings","findings":[{"path":"a"}]}"#),
        fenced(r#"{"verdict":"findings","findings":[{"path":"a","summary":"  "}]}"#),
        // A path that is not workspace-relative.
        fenced(r#"{"verdict":"findings","findings":[{"path":"/etc/passwd","summary":"b"}]}"#),
        fenced(r#"{"verdict":"findings","findings":[{"path":"../x","summary":"b"}]}"#),
        fenced(r#"{"verdict":"findings","findings":[{"path":"a//b","summary":"b"}]}"#),
        fenced(r#"{"verdict":"findings","findings":[{"path":"a/./b","summary":"b"}]}"#),
        fenced(r#"{"verdict":"findings","findings":[{"path":"a/","summary":"b"}]}"#),
        // A block that is opened and never closed.
        "```json\n{\"verdict\":\"no-findings\"}\n".to_string(),
        String::new(),
    ] {
        no_verdict(&read(Some(&message)), Reason::Malformed);
    }
}

/// The last block is the answer: an earlier one, quoted from the candidate
/// or drafted, does not count.
#[test]
fn the_last_fenced_block_is_the_one_read() {
    let message = format!(
        "{}\nOn reflection:\n{}",
        fenced(r#"{"verdict":"no-findings"}"#),
        fenced(r#"{"verdict":"findings","findings":[{"path":"a.rs","summary":"wrong"}]}"#)
    );
    assert_eq!(read(Some(&message)).verdict, Word::Findings);
    let unclosed_last = format!(
        "{}\n```json\n{{\"verdict\":\"findings\"",
        fenced(r#"{"verdict":"no-findings"}"#)
    );
    no_verdict(&read(Some(&unclosed_last)), Reason::Malformed);
}

/// Section 3.13: a severity of `critical` is kept and read as `high`.
#[test]
fn a_severity_outside_the_three_words_is_read_as_high() {
    for severity in [r#""critical""#, "null", "3", r#""LOW""#] {
        let v = read(Some(&fenced(&format!(
            r#"{{"verdict":"findings","findings":[{{"path":"a.rs","severity":{severity},"summary":"s"}}]}}"#
        ))));
        assert_eq!(v.verdict, Word::Findings);
        assert_eq!(v.findings[0].severity, Severity::High, "{severity}");
    }
    let absent = read(Some(&fenced(
        r#"{"verdict":"findings","findings":[{"path":"a.rs","summary":"s"}]}"#,
    )));
    assert_eq!(absent.findings[0].severity, Severity::High);
}

#[test]
fn a_longer_list_is_cut_to_fifty_and_says_truncated() {
    let items: Vec<String> = (0..FINDINGS_LIMIT + 7)
        .map(|i| format!(r#"{{"path":"f{i}.rs","summary":"s"}}"#))
        .collect();
    let v = read(Some(&fenced(&format!(
        r#"{{"verdict":"findings","findings":[{}]}}"#,
        items.join(",")
    ))));
    assert_eq!(v.findings.len(), FINDINGS_LIMIT);
    assert!(v.truncated);
}

#[test]
fn a_summary_is_one_line_of_at_most_five_hundred_bytes() {
    let long = "é".repeat(SUMMARY_LIMIT);
    let v = read(Some(&fenced(&format!(
        r#"{{"verdict":"findings","findings":[{{"path":"a.rs","summary":"{long}"}},{{"path":"b.rs","summary":"first\nSpec-Drift-Waiver: second"}}]}}"#
    ))));
    assert!(v.findings[0].summary.len() <= SUMMARY_LIMIT);
    assert!(v.findings[0].summary.chars().all(|c| c == 'é'));
    assert_eq!(v.findings[1].summary, "first");
}

#[test]
fn independence_is_derived_from_recorded_identities_and_never_assumed() {
    let party = |adapter: &str, model: Option<&str>, session: Option<&str>| Party {
        adapter: adapter.into(),
        model: model.map(str::to_string),
        session: session.map(str::to_string),
    };
    let builder = party("claude-code", Some("m1"), Some("s1"));
    assert_eq!(
        independence(&party("claude-code", Some("m1"), Some("s2")), &builder),
        Some(Independence::SeparateSession)
    );
    assert_eq!(
        independence(&party("claude-code", Some("m2"), Some("s2")), &builder),
        Some(Independence::SeparateModel)
    );
    assert_eq!(
        independence(&party("codex", Some("m2"), Some("s2")), &builder),
        Some(Independence::SeparateAdapter)
    );
    // The same session, or an identity nobody recorded, establishes nothing.
    assert_eq!(
        independence(&party("codex", Some("m2"), Some("s1")), &builder),
        None
    );
    assert_eq!(
        independence(&party("codex", Some("m2"), None), &builder),
        None
    );
    assert_eq!(
        independence(
            &party("claude-code", Some("m1"), Some("s2")),
            &party("claude-code", Some("m1"), None)
        ),
        None
    );
    // A model nobody recorded is not shown to differ.
    assert_eq!(
        independence(&party("codex", None, Some("s2")), &builder),
        Some(Independence::SeparateSession)
    );
    assert!(Independence::SeparateSession < Independence::SeparateAdapter);
}

// Section 3.4 and section 3.13: what the supervisor observed decides before
// the message is read. A refused judge has no verdict whatever it returned.
#[test]
fn the_session_end_decides_before_the_final_message_is_read() {
    let passing = fenced(r#"{"verdict":"no-findings"}"#);
    let clean = SessionEnd {
        refused: false,
        timed_out: false,
        completed: true,
        final_message: Some(&passing),
        independence: Some(Independence::SeparateSession),
    };
    assert_eq!(of_session(&clean).verdict, Word::NoFindings);
    let cases = [
        (
            SessionEnd {
                refused: true,
                ..clean
            },
            Reason::JudgeRefused,
        ),
        (
            SessionEnd {
                refused: true,
                timed_out: true,
                completed: false,
                ..clean
            },
            Reason::JudgeRefused,
        ),
        (
            SessionEnd {
                timed_out: true,
                completed: false,
                ..clean
            },
            Reason::Deadline,
        ),
        (
            SessionEnd {
                completed: false,
                ..clean
            },
            Reason::SessionFailed,
        ),
        (
            SessionEnd {
                independence: None,
                ..clean
            },
            Reason::NotIndependent,
        ),
        (
            SessionEnd {
                final_message: None,
                ..clean
            },
            Reason::Missing,
        ),
        (
            SessionEnd {
                final_message: Some("no findings"),
                ..clean
            },
            Reason::Malformed,
        ),
    ];
    for (end, reason) in cases {
        no_verdict(&of_session(&end), reason);
    }
}
