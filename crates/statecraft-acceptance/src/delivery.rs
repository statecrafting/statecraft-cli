//! The repository's declared delivery check (spec 107).
//!
//! A repository may declare, in its committed project block, the one check
//! its own delivery gate runs. `accept` reads it at the attempt's base and
//! runs it after the spec's Verification passed; this module reads the
//! declaration and decides nothing else. The outcome's type is the
//! acceptance record's, [`statecraft_run::review::DeliveryCheck`].

pub use statecraft_run::review::{DeliveryCheck, DeliveryCheckState};

/// Where the declaration lives, relative to the repository root.
pub const DECLARATION_PATH: &str = ".statecraft/environment.json";

/// Read `project.acceptance.delivery_check` from the bytes of the declaration
/// as committed at the base (spec 107 section 3.1).
///
/// `Ok(None)` is nothing declared: no file, or no `project`, `acceptance` or
/// `delivery_check` member. A file that does not parse, a member of the wrong
/// shape, an empty vector and an empty or non-string word are each malformed
/// and named, because a malformed declaration fails closed.
///
/// # Errors
///
/// The malformation, in words.
pub fn declared(file: Option<&[u8]>) -> Result<Option<Vec<String>>, String> {
    let Some(bytes) = file else {
        return Ok(None);
    };
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("{DECLARATION_PATH} does not parse as JSON: {e}"))?;
    let Some(project) = value.get("project") else {
        return Ok(None);
    };
    if !project.is_object() {
        return Err(format!("{DECLARATION_PATH}: `project` is not an object"));
    }
    let Some(acceptance) = project.get("acceptance") else {
        return Ok(None);
    };
    if !acceptance.is_object() {
        return Err(format!(
            "{DECLARATION_PATH}: `project.acceptance` is not an object"
        ));
    }
    let Some(check) = acceptance.get("delivery_check") else {
        return Ok(None);
    };
    let at = "`project.acceptance.delivery_check`";
    let Some(words) = check.as_array() else {
        return Err(format!(
            "{DECLARATION_PATH}: {at} is not a list of arguments"
        ));
    };
    if words.is_empty() {
        return Err(format!("{DECLARATION_PATH}: {at} is empty"));
    }
    words
        .iter()
        .enumerate()
        .map(|(i, word)| match word.as_str() {
            Some(text) if !text.is_empty() => Ok(text.to_string()),
            Some(_) => Err(format!("{DECLARATION_PATH}: {at}[{i}] is empty")),
            None => Err(format!(
                "{DECLARATION_PATH}: {at}[{i}] is {word}, not a string"
            )),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(value: serde_json::Value) -> Result<Option<Vec<String>>, String> {
        declared(Some(value.to_string().as_bytes()))
    }

    #[test]
    fn delivery_check_absent_at_any_level_declares_nothing() {
        assert_eq!(declared(None), Ok(None));
        assert_eq!(read(json!({})), Ok(None));
        assert_eq!(read(json!({"project": {"review": {}}})), Ok(None));
        assert_eq!(read(json!({"project": {"acceptance": {}}})), Ok(None));
    }

    #[test]
    fn delivery_check_a_vector_is_read_word_for_word() {
        assert_eq!(
            read(json!({"project": {"acceptance": {"delivery_check": ["make", "code"]}}})),
            Ok(Some(vec!["make".into(), "code".into()]))
        );
        // No shell: a word with a space stays one word.
        assert_eq!(
            read(json!({"project": {"acceptance": {"delivery_check": ["sh", "-c", "a; b"]}}})),
            Ok(Some(vec!["sh".into(), "-c".into(), "a; b".into()]))
        );
    }

    #[test]
    fn delivery_check_a_malformed_declaration_is_named_and_never_read_as_none() {
        assert!(declared(Some(b"{")).unwrap_err().contains("does not parse"));
        for (value, says) in [
            (json!({"project": []}), "`project` is not an object"),
            (json!({"project": {"acceptance": "x"}}), "is not an object"),
            (
                json!({"project": {"acceptance": {"delivery_check": "make code"}}}),
                "not a list",
            ),
            (
                json!({"project": {"acceptance": {"delivery_check": []}}}),
                "is empty",
            ),
            (
                json!({"project": {"acceptance": {"delivery_check": ["make", ""]}}}),
                "[1] is empty",
            ),
            (
                json!({"project": {"acceptance": {"delivery_check": ["make", 1]}}}),
                "not a string",
            ),
        ] {
            let error = read(value.clone()).unwrap_err();
            assert!(error.contains(says), "{value}: {error}");
        }
    }
}
