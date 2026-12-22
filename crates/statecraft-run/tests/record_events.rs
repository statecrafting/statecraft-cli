//! Spec 125 section 3.5: the repository's record after a cursor of position
//! and record hash, as a fold over fixture chains.

#[path = "support/record_events_fixture.rs"]
mod fixture;

use statecraft_run::operation::{CursorRefusal, RecordCursor, record_events};
use statecraft_run::record::{Chain, chain_path};

struct Fixture {
    home: tempfile::TempDir,
    target: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
            target: tempfile::tempdir().unwrap(),
        }
    }

    fn populated() -> (Self, fixture::Questions) {
        let f = Self::new();
        let mut chain = Chain::open(f.home.path(), f.target.path()).unwrap().0;
        let questions = fixture::populate(&mut chain);
        (f, questions)
    }

    fn read(&self) -> Chain {
        Chain::read(self.home.path(), self.target.path()).unwrap().0
    }
}

fn cursor(chain: &Chain, position: usize) -> RecordCursor {
    RecordCursor {
        position: position as u64,
        record_hash: chain.records()[position].record_hash.clone(),
    }
}

/// Every page size reads every position once, in order, and ends at the head;
/// each event is the record at its position, whatever run it is of.
#[test]
fn record_events_pages_to_the_head_with_no_gap_or_repeat() {
    let (f, _) = Fixture::populated();
    let chain = f.read();
    let count = chain.records().len();
    for limit in 1..=count + 1 {
        let mut after = None;
        let mut events = Vec::new();
        loop {
            let page = record_events(&chain, after.as_ref(), limit).unwrap();
            assert_eq!(page.after, after);
            assert_eq!(page.head, Some(cursor(&chain, count - 1)));
            assert!(page.events.len() <= limit);
            events.extend(page.events);
            assert_eq!(page.more, events.len() < count, "limit {limit}");
            after = page.next;
            if !page.more {
                break;
            }
        }
        assert_eq!(after, Some(cursor(&chain, count - 1)));
        assert_eq!(events.len(), count);
        for (position, (event, record)) in events.iter().zip(chain.records()).enumerate() {
            assert_eq!(event.position, position as u64);
            assert_eq!(event.record_hash, record.record_hash);
            assert_eq!(event.id, record.id);
            assert_eq!(event.at, record.timestamp);
            assert_eq!(event.entry.as_ref(), Some(&chain.entries()[position]));
            assert!(!event.undecodable);
        }
    }
}

/// At the head there is nothing more, `next` stays the cursor, and what is
/// appended later is exactly what the next read answers.
#[test]
fn record_events_at_the_head_keeps_the_cursor_and_resumes_after_it() {
    let (f, _) = Fixture::populated();
    let chain = f.read();
    let head = cursor(&chain, chain.records().len() - 1);
    let page = record_events(&chain, Some(&head), 10).unwrap();
    assert!(page.events.is_empty() && !page.more);
    assert_eq!(page.next, Some(head.clone()));
    let mut chain = Chain::open(f.home.path(), f.target.path()).unwrap().0;
    fixture::intent(&mut chain, "later");
    let page = record_events(&f.read(), Some(&head), 10).unwrap();
    assert_eq!(page.events.len(), 1);
    assert_eq!(page.events[0].entry.as_ref().unwrap().run_id, "later");
    assert_eq!(page.next, page.head);
}

/// A position holding another hash is a mismatch naming both; a position past
/// the head is ahead; another repository's cursor never matches, even over
/// the same records.
#[test]
fn record_events_refuses_a_mismatched_a_foreign_and_an_ahead_cursor() {
    let (f, _) = Fixture::populated();
    let chain = f.read();
    let mut wrong = cursor(&chain, 2);
    wrong.record_hash = chain.records()[3].record_hash.clone();
    assert_eq!(
        record_events(&chain, Some(&wrong), 10).unwrap_err(),
        CursorRefusal::Mismatch {
            cursor: wrong.clone(),
            found: chain.records()[2].record_hash.clone(),
        }
    );

    let (other, _) = Fixture::populated();
    let foreign = cursor(&other.read(), 2);
    let refusal = record_events(&chain, Some(&foreign), 10).unwrap_err();
    assert_eq!(refusal.reason(), "cursor-mismatch");
    let text = refusal.to_string();
    assert!(text.contains(&foreign.record_hash), "{text}");
    assert!(text.contains(&chain.records()[2].record_hash), "{text}");

    for position in [chain.records().len() as u64, u64::MAX] {
        let ahead = RecordCursor {
            position,
            record_hash: foreign.record_hash.clone(),
        };
        let refusal = record_events(&chain, Some(&ahead), 10).unwrap_err();
        assert_eq!(refusal.reason(), "cursor-ahead");
    }
    let empty = Fixture::new().read();
    let refusal = record_events(&empty, Some(&cursor(&chain, 0)), 10).unwrap_err();
    assert!(matches!(refusal, CursorRefusal::Ahead { head: None, .. }));
}

#[test]
fn record_events_of_an_empty_chain_has_no_cursor() {
    let f = Fixture::new();
    let page = record_events(&f.read(), None, 10).unwrap();
    assert!(page.events.is_empty() && !page.more);
    assert_eq!((page.after, page.next, page.head), (None, None, None));
    assert_eq!(page.torn_tail, None);
}

/// A payload that is no entry is returned marked, at its position, and the
/// cursor of it is one to read after; a torn tail is reported and has none.
#[test]
fn record_events_returns_an_undecodable_record_and_reports_a_torn_tail() {
    let (f, _) = Fixture::populated();
    fixture::append_undecodable(f.home.path(), f.target.path());
    fixture::intent(
        &mut Chain::open(f.home.path(), f.target.path()).unwrap().0,
        "later",
    );
    let complete = std::fs::metadata(chain_path(f.home.path(), f.target.path()))
        .unwrap()
        .len();
    fixture::write_bytes(f.home.path(), f.target.path(), b"{\"partial\":");
    let chain = f.read();
    let page = record_events(&chain, Some(&cursor(&chain, 7)), 1).unwrap();
    let event = &page.events[0];
    assert_eq!((event.position, event.id.as_str()), (8, "later-build"));
    assert!(event.undecodable && event.entry.is_none());
    assert!(page.more);
    let torn = page.torn_tail.unwrap();
    assert_eq!((torn.offset, torn.bytes), (complete, 11));
    let last = record_events(&chain, page.next.as_ref(), 10).unwrap();
    assert_eq!(last.events.len(), 1);
    assert_eq!(last.head, Some(cursor(&chain, 9)));
}

#[test]
fn record_events_cursor_has_one_spelling() {
    let hash = format!("sha256:{}", "0a".repeat(32));
    let cursor = RecordCursor::parse(&format!("41:{hash}")).unwrap();
    assert_eq!(cursor.position, 41);
    assert_eq!(cursor.record_hash, hash);
    assert_eq!(cursor.to_string(), format!("41:{hash}"));
    for text in [
        String::new(),
        "41".into(),
        "41:".into(),
        hash.clone(),
        format!(":{hash}"),
        format!("+41:{hash}"),
        format!("041:{hash}"),
        format!("-1:{hash}"),
        format!("18446744073709551616:{hash}"),
        format!("41:{}", "0a".repeat(32)),
        format!("41:sha256:{}", "0A".repeat(32)),
        format!("41:sha256:{}", "0a".repeat(31)),
        format!("41:{hash} "),
    ] {
        assert_eq!(RecordCursor::parse(&text), None, "{text:?}");
    }
}
