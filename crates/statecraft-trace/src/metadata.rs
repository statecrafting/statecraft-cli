//! Session metadata (spec 097 section 3.7).
//!
//! `--session-metadata <key>=<value>`, repeatable, on `run` and `loop run`.
//! The pairs become the work order member `sessionMetadata` and are copied to
//! every span of the run as `statecraft.session.metadata.<key>`. They are the
//! operator's own text: validated for shape, never scanned for content.

use std::collections::BTreeMap;

/// The work order member the pairs are recorded as.
pub const MEMBER: &str = "sessionMetadata";
/// The attribute prefix each key is exported under.
pub const ATTRIBUTE_PREFIX: &str = "statecraft.session.metadata.";
/// The most pairs one invocation accepts.
pub const MAX_PAIRS: usize = 16;
/// The longest key, in characters.
pub const MAX_KEY: usize = 64;
/// The longest value, in bytes of UTF-8.
pub const MAX_VALUE: usize = 256;

/// Why a pair was refused. Each names the pair's key, never its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// More than [`MAX_PAIRS`] pairs.
    TooMany(usize),
    /// An argument with no `=`.
    NoSeparator,
    /// A key that is empty, too long or has a character outside
    /// `[a-z0-9_.-]`.
    Key(String),
    /// A value that is empty, too long or holds a control character.
    Value(String),
    /// The same key twice.
    Repeated(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::TooMany(n) => write!(f, "{n} session metadata pairs; at most {MAX_PAIRS}"),
            Refusal::NoSeparator => f.write_str("a session metadata pair has no '='"),
            Refusal::Key(k) => write!(
                f,
                "session metadata key {k:?} is not 1 to {MAX_KEY} characters of [a-z0-9_.-]"
            ),
            Refusal::Value(k) => write!(
                f,
                "session metadata value for {k:?} is not 1 to {MAX_VALUE} bytes without a control character"
            ),
            Refusal::Repeated(k) => write!(f, "session metadata key {k:?} is repeated"),
        }
    }
}

impl std::error::Error for Refusal {}

fn key_ok(key: &str) -> bool {
    (1..=MAX_KEY).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
}

fn value_ok(value: &str) -> bool {
    (1..=MAX_VALUE).contains(&value.len()) && !value.chars().any(char::is_control)
}

/// Validate the flag's arguments, each `<key>=<value>` split at the first
/// `=`, into the member's map.
///
/// # Errors
///
/// The first [`Refusal`] in argument order, after the count.
pub fn parse<S: AsRef<str>>(arguments: &[S]) -> Result<BTreeMap<String, String>, Refusal> {
    if arguments.len() > MAX_PAIRS {
        return Err(Refusal::TooMany(arguments.len()));
    }
    let mut pairs = BTreeMap::new();
    for argument in arguments {
        let (key, value) = argument
            .as_ref()
            .split_once('=')
            .ok_or(Refusal::NoSeparator)?;
        if !key_ok(key) {
            return Err(Refusal::Key(key.to_string()));
        }
        if !value_ok(value) {
            return Err(Refusal::Value(key.to_string()));
        }
        if pairs.insert(key.to_string(), value.to_string()).is_some() {
            return Err(Refusal::Repeated(key.to_string()));
        }
    }
    Ok(pairs)
}

/// Whether a recorded member is one [`parse`] could have produced. The
/// projection copies only such a member, so a record written by hand cannot
/// widen what is exported.
#[must_use]
pub fn is_valid(member: &BTreeMap<String, String>) -> bool {
    member.len() <= MAX_PAIRS && member.iter().all(|(k, v)| key_ok(k) && value_ok(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r5_pairs_parse_into_a_sorted_member() {
        let pairs = parse(&["team=infra", "ticket.id=OPS-12", "x=a=b"]).unwrap();
        assert_eq!(
            pairs.into_iter().collect::<Vec<_>>(),
            vec![
                ("team".to_string(), "infra".to_string()),
                ("ticket.id".to_string(), "OPS-12".to_string()),
                ("x".to_string(), "a=b".to_string()),
            ]
        );
        assert_eq!(parse::<&str>(&[]).unwrap(), BTreeMap::new());
    }

    #[test]
    fn r5_each_shape_rule_refuses() {
        assert_eq!(parse(&["novalue"]), Err(Refusal::NoSeparator));
        assert_eq!(parse(&["=v"]), Err(Refusal::Key(String::new())));
        assert_eq!(parse(&["Team=v"]), Err(Refusal::Key("Team".into())));
        assert_eq!(
            parse(&[format!("{}=v", "k".repeat(65))]),
            Err(Refusal::Key("k".repeat(65)))
        );
        assert!(parse(&[format!("{}=v", "k".repeat(64))]).is_ok());
        assert_eq!(parse(&["k="]), Err(Refusal::Value("k".into())));
        assert_eq!(parse(&["k=a\tb"]), Err(Refusal::Value("k".into())));
        assert_eq!(
            parse(&[format!("k={}", "v".repeat(257))]),
            Err(Refusal::Value("k".into()))
        );
        assert!(parse(&[format!("k={}", "é".repeat(128))]).is_ok());
        assert_eq!(parse(&["k=1", "k=2"]), Err(Refusal::Repeated("k".into())));
        let many: Vec<String> = (0..17).map(|i| format!("k{i}=v")).collect();
        assert_eq!(parse(&many), Err(Refusal::TooMany(17)));
        assert!(parse(&many[..16]).is_ok());
    }

    #[test]
    fn a_refusal_names_the_key_and_never_the_value() {
        let shown = parse(&["k=secret\u{7}"]).unwrap_err().to_string();
        assert!(shown.contains("\"k\""));
        assert!(!shown.contains("secret"));
    }
}
