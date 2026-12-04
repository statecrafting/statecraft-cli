//! The `completion` member of the project block's `review` (spec 085
//! section 3.2).
//!
//! It says who marks a spec complete: a person (`owner`, also what an absent
//! member means) or `land open` (`delivery`). Only the committed project
//! layer supplies it, and the caller reads it at the run's base revision,
//! never from a candidate. This module reads the member's shape and nothing
//! else: when delivery completes a spec is `land open`'s to decide.

use serde_json::Value;

/// The dotted name of the member, as a refusal names it.
pub const MEMBER: &str = "project.review.completion";

/// Who completes a spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    /// A person. Delivery never changes a spec's lifecycle.
    Owner,
    /// `land open`, when spec 085 section 3.3 holds.
    Delivery,
}

impl Completion {
    /// The committed word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Delivery => "delivery",
        }
    }

    /// Read the member from the project block's `review` member. Absent,
    /// either the member or `review` itself, is [`Completion::Owner`].
    ///
    /// # Errors
    ///
    /// A value other than the two words, naming the member.
    pub fn from_review(review: Option<&Value>) -> Result<Self, String> {
        match review.and_then(|r| r.get("completion")) {
            None => Ok(Self::Owner),
            Some(Value::String(word)) if word == "owner" => Ok(Self::Owner),
            Some(Value::String(word)) if word == "delivery" => Ok(Self::Delivery),
            Some(other) => Err(format!(
                "{MEMBER} is {other}, and this product reads only `owner` or `delivery`"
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
