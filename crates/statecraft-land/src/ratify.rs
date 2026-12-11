//! The ratification change of `land ratify` (spec 130 sections 3.6 and 3.7):
//! the one edit to a draft's text, the fixed entry it appends, the commit's
//! message, the branch and the pull request's body.
//!
//! Everything here is decided from bytes given: nothing reads a work tree,
//! runs the producer or reaches a remote. The confined refresh is the
//! product home's, the tree bound and the commit are [`crate::completion`]'s
//! and [`crate::deliver`]'s, and the order and the record are the command
//! surface's.

/// The branch a ratification is pushed as: `statecraft/ratify/<spec-id>`.
pub const BRANCH_PREFIX: &str = "statecraft/ratify/";

/// The body line that names the ratification record.
pub const RECORD_LINE: &str = "Statecraft-Ratification-Record: ";

/// The one branch `land ratify` pushes for `spec_id`.
#[must_use]
pub fn branch(spec_id: &str) -> String {
    format!("{BRANCH_PREFIX}{spec_id}")
}

/// The spec a ratification branch names, when `branch` is one.
#[must_use]
pub fn spec_of_branch(branch: &str) -> Option<&str> {
    branch
        .strip_prefix(BRANCH_PREFIX)
        .filter(|id| !id.is_empty() && !id.contains('/'))
}

/// The commit's subject and the pull request's title: `spec(<NNN>):
/// ratification by the owner's review-exception approval`, where `<NNN>` is
/// the spec id's number, the digits its id begins with (the whole id when it
/// begins with none).
#[must_use]
pub fn title(spec_id: &str) -> String {
    let digits = spec_id.bytes().take_while(u8::is_ascii_digit).count();
    let number = if digits == 0 {
        spec_id
    } else {
        &spec_id[..digits]
    };
    format!("spec({number}): ratification by the owner's review-exception approval")
}

/// The fixed entry of section 3.6 step 2, as the lines of one paragraph.
/// Only the date, the sha256, the head and the record's digest are
/// substituted: no operator name and no reason.
#[must_use]
pub fn entry(date: &str, sha256: &str, head: &str, record: &str) -> Vec<String> {
    vec![
        format!("**{date}: ratification.** This change flips the spec from `draft` to"),
        format!("`approved` for the text with sha256 `{sha256}` at `{head}` (ratification"),
        format!("record `{record}`). The flip takes effect only through the owner's"),
        "approval of the `review-exception` Environment on this pull request's".to_string(),
        "run, which the gate enforces and which is the ratification of record.".to_string(),
        "This entry records that mechanism; it is not itself evidence of the".to_string(),
        "approval.".to_string(),
    ]
}

/// Why the edit of section 3.6 step 2 cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    /// The front matter has no single line that begins `status:`.
    SpecNotDraft,
    /// No single level-two section's heading ends `Resolved decisions` or
    /// `Decisions`.
    NoDecisionsSection,
}

impl EditError {
    /// The refusal word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::SpecNotDraft => "spec-not-draft",
            Self::NoDecisionsSection => "no-decisions-section",
        }
    }
}

fn bare(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n")
        .map_or(line, |l| l.strip_suffix(b"\r").unwrap_or(l))
}

/// Section 3.6 step 2. In the front matter (between the first two `---`
/// lines) the one line that begins `status:` becomes `status: approved`, its
/// line ending kept. Then `entry` is inserted as the last paragraph of the
/// one level-two section whose heading ends `Resolved decisions` or
/// `Decisions`: after the section's last line that is not blank, behind one
/// blank line. No other byte changes.
///
/// # Errors
///
/// [`EditError`]: which of the two the text does not hold exactly once.
pub fn edit(spec: &[u8], entry: &[String]) -> Result<Vec<u8>, EditError> {
    let lines: Vec<&[u8]> = spec.split_inclusive(|b| *b == b'\n').collect();
    let mut fences = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| bare(l) == b"---")
        .map(|(i, _)| i);
    let (Some(open), Some(close)) = (fences.next(), fences.next()) else {
        return Err(EditError::SpecNotDraft);
    };
    if lines[..open].iter().any(|l| !bare(l).is_empty()) {
        return Err(EditError::SpecNotDraft);
    }
    let mut found = (open + 1..close).filter(|i| lines[*i].starts_with(b"status:"));
    let (Some(status), None) = (found.next(), found.next()) else {
        return Err(EditError::SpecNotDraft);
    };
    let ending = &lines[status][bare(lines[status]).len()..];
    let ending: &[u8] = if ending.is_empty() { b"\n" } else { ending };

    // The level-two headings of the body, outside fenced code.
    let mut fenced = false;
    let mut headings = Vec::new();
    for (i, line) in lines.iter().enumerate().skip(close + 1) {
        let text = bare(line);
        let trimmed = text.trim_ascii_start();
        if trimmed.starts_with(b"```") || trimmed.starts_with(b"~~~") {
            fenced = !fenced;
        } else if !fenced && (text.starts_with(b"## ") || text.starts_with(b"# ")) {
            headings.push(i);
        }
    }
    let decides = |i: &usize| {
        let text = bare(lines[*i]).trim_ascii_end();
        text.starts_with(b"## ")
            && (text.ends_with(b"Resolved decisions") || text.ends_with(b"Decisions"))
    };
    let mut sections = headings.iter().copied().filter(|i| decides(i));
    let (Some(heading), None) = (sections.next(), sections.next()) else {
        return Err(EditError::NoDecisionsSection);
    };
    let end = headings
        .iter()
        .copied()
        .find(|i| *i > heading)
        .unwrap_or(lines.len());
    let last = (heading..end)
        .rev()
        .find(|i| !bare(lines[*i]).trim_ascii().is_empty())
        .unwrap_or(heading);

    let mut out = Vec::with_capacity(spec.len() + 512);
    for (i, line) in lines.iter().enumerate() {
        if i == status {
            out.extend_from_slice(b"status: approved");
            out.extend_from_slice(ending);
        } else {
            out.extend_from_slice(line);
        }
        if i == last {
            // A last line the file ends on, with no line ending of its own.
            if !line.ends_with(b"\n") {
                out.extend_from_slice(ending);
            }
            out.extend_from_slice(ending);
            for text in entry {
                out.extend_from_slice(text.as_bytes());
                out.extend_from_slice(ending);
            }
            // The next heading follows a blank line, as it did or as a
            // paragraph needs.
            if last + 1 == end && end < lines.len() {
                out.extend_from_slice(ending);
            }
        }
    }
    Ok(out)
}

/// The pull request's body (section 3.7): three fixed lines, every value an
/// identifier, a digest or a closed word. `act` is the act's id and its
/// assurance, or `not-recorded`. The operator's name and reason are never
/// given to this function.
#[must_use]
pub fn body(
    spec_id: &str,
    sha256: &str,
    blob: &str,
    head: &str,
    record: &str,
    act: &str,
) -> String {
    format!(
        "Statecraft-Ratification: {spec_id} sha256 {sha256} blob {blob} head {head}\n\
         {RECORD_LINE}{record}\n\
         Statecraft-Ratification-Act: {act}\n"
    )
}

/// The record digest a ratification pull request's body names: the value of
/// its one `Statecraft-Ratification-Record` line, when it is 64 lowercase
/// hexadecimal digits.
#[must_use]
pub fn record_of_body(body: &str) -> Option<&str> {
    let mut named = body.lines().filter_map(|l| l.strip_prefix(RECORD_LINE));
    let (Some(record), None) = (named.next(), named.next()) else {
        return None;
    };
    let record = record.trim_end();
    (record.len() == 64
        && record
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then_some(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = "---\nid: \"107-x\"\nstatus: draft\nimplementation: pending\n---\n\n# 107\n\n\
        status: prose\n\n## 5. Resolved decisions\n\n**2026-12-01: a choice.** Made.\n\n\
        ## 6. Open\n\nNothing.\n";

    fn paragraph() -> Vec<String> {
        entry("2026-12-10", &"a".repeat(64), "abc123", &"b".repeat(64))
    }

    #[test]
    fn the_edit_flips_the_status_line_and_appends_the_entry_and_changes_nothing_else() {
        let edited = String::from_utf8(edit(SPEC.as_bytes(), &paragraph()).unwrap()).unwrap();
        let entry = paragraph().join("\n");
        assert_eq!(
            edited,
            SPEC.replace("status: draft\n", "status: approved\n")
                .replace("Made.\n\n## 6.", &format!("Made.\n\n{entry}\n\n## 6."))
        );
        // The implementation line and the prose that begins `status:` stay.
        assert!(edited.contains("implementation: pending\n"));
        assert!(edited.contains("\nstatus: prose\n"));
        // The entry is fixed text: the date, the three values, nothing typed.
        assert!(entry.starts_with("**2026-12-10: ratification.** This change flips"));
        assert!(entry.contains(&format!("sha256 `{}` at `abc123`", "a".repeat(64))));
        assert!(entry.contains(&format!("record `{}`)", "b".repeat(64))));
    }

    #[test]
    fn the_entry_is_the_last_paragraph_of_a_section_the_file_ends_on() {
        for (spec, expected_tail) in [
            (
                "---\nstatus: draft\n---\n\n## Decisions\n\nOne.\n",
                "One.\n\nE1\nE2\n",
            ),
            (
                "---\nstatus: draft\n---\n\n## Decisions\n\nOne.",
                "One.\n\nE1\nE2\n",
            ),
            (
                "---\nstatus: draft\n---\n\n## Decisions\n\nOne.\n\n\n",
                "One.\n\nE1\nE2\n\n\n",
            ),
            (
                "---\nstatus: draft\n---\n\n## Decisions\n",
                "## Decisions\n\nE1\nE2\n",
            ),
            // No blank line before the next heading: one is added.
            (
                "---\nstatus: draft\n---\n\n## Decisions\nOne.\n## Next\n",
                "One.\n\nE1\nE2\n\n## Next\n",
            ),
            // A lower heading belongs to the section, and a heading inside
            // fenced code is not one.
            (
                "---\nstatus: draft\n---\n\n## 5. Resolved decisions\n\n### A\n\n```\n## Decisions\n```\n\n# End\n",
                "```\n## Decisions\n```\n\nE1\nE2\n\n# End\n",
            ),
        ] {
            let lines = vec!["E1".to_string(), "E2".to_string()];
            let edited = String::from_utf8(edit(spec.as_bytes(), &lines).unwrap()).unwrap();
            assert!(edited.ends_with(expected_tail), "{spec:?} gave {edited:?}");
            assert!(
                edited.starts_with("---\nstatus: approved\n---\n"),
                "{edited:?}"
            );
        }
        // The file's line ending is kept.
        let crlf = "---\r\nstatus: draft\r\n---\r\n\r\n## Decisions\r\n\r\nOne.\r\n";
        let edited = edit(crlf.as_bytes(), &["E".to_string()]).unwrap();
        assert_eq!(
            String::from_utf8(edited).unwrap(),
            "---\r\nstatus: approved\r\n---\r\n\r\n## Decisions\r\n\r\nOne.\r\n\r\nE\r\n"
        );
    }

    #[test]
    fn no_single_status_line_is_spec_not_draft_and_no_single_section_is_no_decisions_section() {
        let lines = paragraph();
        for spec in [
            "no front matter\n\n## Decisions\n",
            "---\nid: x\n---\n\nstatus: draft\n\n## Decisions\n",
            "---\nstatus: draft\nstatus: draft\n---\n\n## Decisions\n",
            "---\nstatus: draft\n\n## Decisions\n",
        ] {
            assert_eq!(
                edit(spec.as_bytes(), &lines),
                Err(EditError::SpecNotDraft),
                "{spec:?}"
            );
        }
        for spec in [
            "---\nstatus: draft\n---\n\n## 3. Behavior\n",
            "---\nstatus: draft\n---\n\n## Decisions\n\n## 5. Resolved decisions\n",
            "---\nstatus: draft\n---\n\n### Decisions\n",
            "---\nstatus: draft\n---\n\n```\n## Decisions\n```\n",
            "---\nstatus: draft\n---\n\n## Decisions made\n",
        ] {
            assert_eq!(
                edit(spec.as_bytes(), &lines),
                Err(EditError::NoDecisionsSection),
                "{spec:?}"
            );
        }
        assert_eq!(EditError::SpecNotDraft.word(), "spec-not-draft");
        assert_eq!(EditError::NoDecisionsSection.word(), "no-decisions-section");
    }

    #[test]
    fn the_title_the_branch_and_the_body_hold_only_identifiers_digests_and_closed_words() {
        assert_eq!(
            title("130-ratify-verb"),
            "spec(130): ratification by the owner's review-exception approval"
        );
        assert_eq!(
            title("draft"),
            "spec(draft): ratification by the owner's review-exception approval"
        );
        assert_eq!(
            branch("130-ratify-verb"),
            "statecraft/ratify/130-ratify-verb"
        );
        assert_eq!(
            spec_of_branch("statecraft/ratify/130-ratify-verb"),
            Some("130-ratify-verb")
        );
        assert_eq!(spec_of_branch("statecraft/107-x/1"), None);
        assert_eq!(spec_of_branch("statecraft/ratify/"), None);
        let record = "c".repeat(64);
        let body = body(
            "107-x",
            &"a".repeat(64),
            "b10b",
            "4ead",
            &record,
            "not-recorded",
        );
        assert_eq!(
            body,
            format!(
                "Statecraft-Ratification: 107-x sha256 {} blob b10b head 4ead\n\
                 Statecraft-Ratification-Record: {record}\n\
                 Statecraft-Ratification-Act: not-recorded\n",
                "a".repeat(64)
            )
        );
        assert_eq!(record_of_body(&body), Some(record.as_str()));
        assert_eq!(
            record_of_body("Statecraft-Ratification-Record: typed words\n"),
            None
        );
        assert_eq!(record_of_body(&format!("{body}{body}")), None);
        assert_eq!(record_of_body("no such line"), None);
    }
}
