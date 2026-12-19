//! The `completion` member of the project block's `review` (spec 085
//! section 3.2).
//!
//! It says who marks a spec complete: a person (`owner`, also what an absent
//! member means), `land open` (`delivery`), or a person whose hand-made move
//! to complete a no-findings AI review admits (`review`, spec 166 section
//! 3.6). `platform` is reserved for a later spec and refused. Only the
//! committed project
//! layer supplies it, and the caller reads it at the run's base revision,
//! never from a candidate. This module reads the member's shape and nothing
//! else: when delivery completes a spec is `land open`'s to decide.

use serde_json::Value;

/// The dotted name of the member, as a refusal names it.
pub const MEMBER: &str = "project.review.completion";

/// The word reserved for a policy that defers to the platform's authority
/// policy (spec 166 section 3.6). This product refuses it.
pub const RESERVED: &str = "platform";

/// What an adopter gives up by declaring `review` (spec 166 section 3.9),
/// one item per line, as a plan and `doctor --remote` show it.
pub const REVIEW_GIVES_UP: &str = "\
- A person. Under owner the owner signs every completion; under review a model reviewer's verdict admits it. An AI review that returns no-findings on a flip that is wrong (code not actually complete, a requirement unbuilt, a test that does not test it) lands with no human.
- The suite. delivery exempts only a completion land open decided after an acceptance in force ran the spec's whole suite (spec 085 section 3.3), though the gate proves only the commit's shape (spec 134 section 3.6). review asks for no acceptance: the reviewer reads the diff's hunks, not the spec's verification run.
- A deterministic answer. One head can draw findings, then no-findings on a re-run; the gate counts no earlier verdict, so re-running the review until it passes admits the move.
- A signed record. The owner's signature records who completed the spec; under review the record is the review's evidence artifact, kept for the run's retention period.
- What it keeps. A review with findings, a skipped review and every other reserved act still need the owner. Compared with delivery, review admits a hand-made flip anywhere in a pull request and needs no run of the product; delivery admits only the completion commit and does not depend on the reviewer's verdict for the flip.
";

/// Who completes a spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    /// A person. Delivery never changes a spec's lifecycle.
    Owner,
    /// `land open`, when spec 085 section 3.3 holds.
    Delivery,
    /// A person, whose move to complete a no-findings AI review admits in
    /// the gate (spec 166). `land open` completes nothing under it, as under
    /// [`Completion::Owner`], and its detail names `review`.
    Review,
}

impl Completion {
    /// The committed word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Delivery => "delivery",
            Self::Review => "review",
        }
    }

    /// Read the member from the project block's `review` member. Absent,
    /// either the member or `review` itself, is [`Completion::Owner`].
    ///
    /// # Errors
    ///
    /// The reserved word `platform`, naming the member and saying it is
    /// reserved for a later spec; any value other than the three words,
    /// naming the member.
    pub fn from_review(review: Option<&Value>) -> Result<Self, String> {
        match review.and_then(|r| r.get("completion")) {
            None => Ok(Self::Owner),
            Some(Value::String(word)) if word == "owner" => Ok(Self::Owner),
            Some(Value::String(word)) if word == "delivery" => Ok(Self::Delivery),
            Some(Value::String(word)) if word == "review" => Ok(Self::Review),
            Some(Value::String(word)) if word == RESERVED => Err(format!(
                "{MEMBER} is \"{RESERVED}\", which is reserved for a later spec and not \
                 read by this product"
            )),
            Some(other) => Err(format!(
                "{MEMBER} is {other}, and this product reads only `owner`, `delivery` or `review`"
            )),
        }
    }

    /// Read the member from a declaration's bytes, as committed at one
    /// revision; `None` when that revision holds no declaration.
    ///
    /// # Errors
    ///
    /// A declaration that is not JSON, or a member that is not a value this
    /// product reads.
    pub fn from_declaration(bytes: Option<&[u8]>) -> Result<Self, String> {
        let Some(bytes) = bytes else {
            return Ok(Self::Owner);
        };
        let declaration: Value = serde_json::from_slice(bytes)
            .map_err(|e| format!("the declaration does not parse as JSON: {e}"))?;
        Self::from_review(declaration.get("project").and_then(|p| p.get("review")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(value: &Value) -> Result<Completion, String> {
        Completion::from_review(Some(&json!({ "completion": value })))
    }

    #[test]
    fn review_reads_as_itself() {
        assert_eq!(read(&json!("review")), Ok(Completion::Review));
        assert_eq!(Completion::Review.word(), "review");
        let declared =
            json!({"version": 2, "pins": {}, "project": {"review": {"completion": "review"}}});
        assert_eq!(
            Completion::from_declaration(Some(declared.to_string().as_bytes())),
            Ok(Completion::Review)
        );
    }

    #[test]
    fn platform_is_refused_as_reserved_naming_the_member() {
        let refused = read(&json!("platform")).unwrap_err();
        assert!(refused.contains(MEMBER), "{refused}");
        assert!(refused.contains("platform"), "{refused}");
        assert!(refused.contains("reserved for a later spec"), "{refused}");
    }

    #[test]
    fn any_other_value_is_refused_as_before() {
        for value in [
            json!("always"),
            json!("Review"),
            json!("PLATFORM"),
            json!(1),
        ] {
            let refused = read(&value).unwrap_err();
            assert!(refused.contains(MEMBER), "{refused}");
            assert!(!refused.contains("reserved"), "{refused}");
        }
    }

    #[test]
    fn what_an_adopter_gives_up_names_each_item_of_section_3_9() {
        for item in [
            "- A person.",
            "- The suite.",
            "- A deterministic answer.",
            "- A signed record.",
            "- What it keeps.",
        ] {
            assert!(REVIEW_GIVES_UP.contains(item), "{item}");
        }
        assert!(!REVIEW_GIVES_UP.contains('\u{2014}'));
    }
}
