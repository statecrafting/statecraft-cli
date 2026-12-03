//! Checks: what a judge is asked (spec 082 section 3.2).
//!
//! A check is a name and the instructions a judge is given under it. Two are
//! built in, and a project declares more in `project.review.checks` of its
//! committed declaration. `acceptance` is spec 080's name for spec 005's
//! `accept`: it is answered by the acceptance record and never given to a
//! judge.

use serde_json::Value;

/// Whether the change does what the spec's obligations in force require.
pub const SPEC_CONFORMANCE: &str = "spec-conformance";
/// Whether each obligation in force is exercised by a test in the candidate.
pub const COVERAGE: &str = "coverage";
/// Spec 080's one name: spec 005's `accept`. Not a judge check.
pub const ACCEPTANCE: &str = "acceptance";
/// The most bytes a declared check's instructions file may hold.
pub const INSTRUCTIONS_LIMIT: usize = 16 * 1024;

/// The instructions shipped with this binary for a built-in check.
#[must_use]
pub fn builtin(name: &str) -> Option<&'static str> {
    match name {
        SPEC_CONFORMANCE => Some(
            "Decide whether the change does what the spec's obligations in force require, \
             contradicts none of them, and changes nothing the spec gives no reason for. \
             Report each obligation the change fails or contradicts, and each change the spec \
             gives no reason for, as one finding.",
        ),
        COVERAGE => Some(
            "Decide whether each obligation in force is exercised by a test the candidate \
             contains. Report each obligation no test exercises as one finding whose summary \
             names the obligation.",
        ),
        _ => None,
    }
}

/// Whether a string has a check name's shape: lowercase letters, digits and
/// hyphens, and at least one of them.
#[must_use]
pub fn well_formed(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A check the project declares: its name and where its instructions are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// The check's name.
    pub name: String,
    /// A workspace-relative path, read at the run's base revision.
    pub instructions: String,
}

/// Whether `path` is workspace-relative: not empty, not absolute, free of
/// control characters, and made of segments none of which is empty, `.` or
/// `..`. The one definition this crate has, for a declared check's
/// instructions and for a finding's path alike.
pub(crate) fn relative(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Read `project.review.checks` from the `review` member.
///
/// An absent member declares nothing. A malformed declaration is refused
/// naming the entry: a name outside the shape, a built-in name or
/// `acceptance`, a member other than `instructions`, and a path that is not
/// workspace-relative.
///
/// # Errors
///
/// The entry and what is wrong with it.
pub fn declared(review: Option<&Value>) -> Result<Vec<Declared>, String> {
    let Some(checks) = review.and_then(|r| r.get("checks")) else {
        return Ok(Vec::new());
    };
    let map = checks
        .as_object()
        .ok_or_else(|| "project.review.checks is not an object".to_string())?;
    let mut out = Vec::with_capacity(map.len());
    for (name, entry) in map {
        let at = format!("project.review.checks.{name}");
        if !well_formed(name) {
            return Err(format!(
                "{at}: a check name is lowercase letters, digits and hyphens"
            ));
        }
        if builtin(name).is_some() || name == ACCEPTANCE {
            return Err(format!("{at}: the name is already defined"));
        }
        let object = entry
            .as_object()
            .filter(|o| o.len() == 1)
            .ok_or_else(|| format!("{at}: expected exactly the member `instructions`"))?;
        let path = object
            .get("instructions")
            .and_then(Value::as_str)
            .filter(|p| relative(p))
            .ok_or_else(|| format!("{at}.instructions is not a workspace-relative path"))?;
        out.push(Declared {
            name: name.clone(),
            instructions: path.to_string(),
        });
    }
    Ok(out)
}

/// Whether a name is one a judge can be given: built in, or declared.
#[must_use]
pub fn is_judge_check(name: &str, declared: &[Declared]) -> bool {
    builtin(name).is_some() || declared.iter().any(|d| d.name == name)
}

/// The instructions of a declared check, from the bytes its file holds at
/// the base.
///
/// # Errors
///
/// A file over [`INSTRUCTIONS_LIMIT`] or not UTF-8, naming the entry.
pub fn instructions(declared: &Declared, bytes: &[u8]) -> Result<String, String> {
    let at = format!("project.review.checks.{}", declared.name);
    if bytes.len() > INSTRUCTIONS_LIMIT {
        return Err(format!(
            "{at}: {} holds {} bytes, more than {INSTRUCTIONS_LIMIT}",
            declared.instructions,
            bytes.len()
        ));
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|_| format!("{at}: {} is not UTF-8", declared.instructions))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_declared_check_is_read_and_a_malformed_one_names_its_entry() {
        let review = json!({"checks": {"security": {"instructions": "docs/review/security.md"}}});
        let checks = declared(Some(&review)).unwrap();
        assert_eq!(checks[0].name, "security");
        assert!(is_judge_check("security", &checks));
        assert!(is_judge_check(COVERAGE, &[]));
        assert!(!is_judge_check(ACCEPTANCE, &checks));
        for (bad, names) in [
            (
                json!({"checks": {"Sec": {"instructions": "a"}}}),
                "checks.Sec",
            ),
            (
                json!({"checks": {"coverage": {"instructions": "a"}}}),
                "already defined",
            ),
            (
                json!({"checks": {"acceptance": {"instructions": "a"}}}),
                "already defined",
            ),
            (
                json!({"checks": {"x": {"instructions": "/etc/passwd"}}}),
                "workspace-relative",
            ),
            (
                json!({"checks": {"x": {"instructions": "a/../b"}}}),
                "workspace-relative",
            ),
            (
                json!({"checks": {"x": {"instructions": "a", "more": 1}}}),
                "exactly",
            ),
            (json!({"checks": []}), "not an object"),
        ] {
            let error = declared(Some(&bad)).unwrap_err();
            assert!(error.contains(names), "{error}");
        }
        assert!(declared(None).unwrap().is_empty());
    }

    #[test]
    fn instructions_are_bounded_and_utf8() {
        let check = Declared {
            name: "x".into(),
            instructions: "x.md".into(),
        };
        assert_eq!(instructions(&check, b"read it").unwrap(), "read it");
        assert!(instructions(&check, &vec![b'a'; INSTRUCTIONS_LIMIT + 1]).is_err());
        assert!(instructions(&check, &[0xff, 0xfe]).is_err());
    }
}
