//! The admission gate's per-call answers (spec 099 sections 3.2 and 3.4).
//!
//! A gate refuses its own failures, and [`crate::launch::GATE_SCRIPT`] does
//! for every failure it can see. Each answer it gives is also logged as one
//! `call <identity> <admitted|refused>` line, the identity being the
//! `tool_use_id` the provider gave the call, or [`NO_IDENTITY`] where it gave
//! none the gate could attribute. Those lines are not consultations: every
//! reader that counts consultations leaves them out through [`is_call_line`].

/// How a gate log line that records an answer begins: `call <identity>
/// <admitted|refused>`.
pub const CALL_LINE: &str = "call ";

/// The identity a gate logs when the provider gave it none it could read.
pub const NO_IDENTITY: &str = "-";

/// Whether a gate log line records an answer for a call identity, rather
/// than a consultation word.
#[must_use]
pub fn is_call_line(line: &str) -> bool {
    line.starts_with(CALL_LINE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_line_is_told_from_a_consultation_word() {
        assert!(is_call_line("call toolu_1 admitted"));
        assert!(is_call_line(&format!("{CALL_LINE}{NO_IDENTITY} refused")));
        for word in [
            "admitted",
            "refused",
            "withheld: the call could not be held",
        ] {
            assert!(!is_call_line(word), "{word}");
        }
    }
}
