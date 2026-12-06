//! `provider token set`, `provider token clear` and `provider token show`
//! (spec 042 section 3.2).
//!
//! `set` reads the token from standard input, never from an argument, so it
//! is not in the process table or a shell history. No answer, message or
//! rendering carries the token; `show` says only whether one is stored.
//!
//! Spec 101: `set --helper [--timeout <duration>] [--cache <duration>] --
//! <program> [<argument>...]` names a credential helper instead, the one act
//! by which a helper is configured. `show` names the backend, `file` or
//! `helper`, and never runs the helper or prints its argument vector.

use serde_json::{Value, json};
use statecraft_home::provider_token::{self, TokenError};
use std::io::Read;
use std::path::Path;

use crate::exit::Exit;
use crate::render::{Answer, ErrorKind};

/// What a provider verb returns.
pub type Outcome = Result<Answer<Value>, String>;

fn no_operands(rest: &[String], usage: &str) -> Result<(), String> {
    match rest.iter().find(|a| a.as_str() != "--json") {
        Some(_) => Err(usage.to_string()),
        None => Ok(()),
    }
}

fn refusal(e: &TokenError) -> Answer<Value> {
    let kind = match e {
        TokenError::Io(_) => {
            return Answer::new(json!({}), Exit::Failed, e.to_string()).with_kind(ErrorKind::Io);
        }
        TokenError::Malformed(_) => ErrorKind::Validation,
        _ => ErrorKind::Refused,
    };
    Answer::new(json!({}), Exit::Refused, e.to_string()).with_kind(kind)
}

const HELPER_USAGE: &str = "usage: provider token set --helper [--timeout <duration>] [--cache <duration>] -- <program> [<argument>...]";

/// `provider token set --helper ...` (spec 101 section 3.1): the options
/// before `--`, and everything after it as the argument vector, verbatim.
fn helper_set(home: &Path, rest: &[String]) -> Outcome {
    let split = rest
        .iter()
        .position(|a| a == "--")
        .ok_or_else(|| HELPER_USAGE.to_string())?;
    let (options, argv) = (&rest[..split], &rest[split + 1..]);
    if argv.is_empty() {
        return Err(HELPER_USAGE.to_string());
    }
    let mut timeout = None;
    let mut cache = None;
    let mut options = options.iter();
    while let Some(option) = options.next() {
        let slot = match option.as_str() {
            "--helper" => continue,
            "--timeout" => &mut timeout,
            "--cache" => &mut cache,
            _ => return Err(HELPER_USAGE.to_string()),
        };
        let value = options.next().ok_or_else(|| HELPER_USAGE.to_string())?;
        if slot.is_some() {
            return Err(HELPER_USAGE.to_string());
        }
        *slot = Some(
            statecraft_run::work_order::parse_duration(value)
                .map_err(|e| format!("{option}: {e}"))?,
        );
    }
    Ok(
        match provider_token::helper::set(home, argv.to_vec(), timeout, cache) {
            Ok(()) => Answer::new(
                json!({"stored": true, "backend": provider_token::Backend::Helper.word()}),
                Exit::Ok,
                "the provider token helper is configured, owner-only, under the product home; it runs at each launch",
            ),
            Err(e) => refusal(&e),
        },
    )
}

/// `provider token set`: store the token read from standard input, or,
/// with `--helper`, name the helper that prints it.
pub fn token_set(home: &Path, rest: &[String]) -> Outcome {
    if rest
        .iter()
        .take_while(|a| *a != "--")
        .any(|a| a == "--helper")
    {
        return helper_set(home, rest);
    }
    no_operands(
        rest,
        "usage: provider token set   (the token is read from standard input), or provider token set --helper [--timeout <duration>] [--cache <duration>] -- <program> [<argument>...]",
    )?;
    let mut input = Vec::new();
    if std::io::stdin()
        .take(64 * 1024)
        .read_to_end(&mut input)
        .is_err()
    {
        return Ok(
            Answer::new(json!({}), Exit::Failed, "standard input could not be read")
                .with_kind(ErrorKind::Io),
        );
    }
    Ok(match provider_token::set(home, &input) {
        Ok(()) => Answer::new(
            json!({"stored": true, "backend": provider_token::Backend::File.word()}),
            Exit::Ok,
            "the provider token is stored, owner-only, under the product home",
        ),
        Err(e) => refusal(&e),
    })
}

/// `provider token clear`: remove the stored token.
pub fn token_clear(home: &Path, rest: &[String]) -> Outcome {
    no_operands(rest, "usage: provider token clear")?;
    Ok(match provider_token::clear(home) {
        Ok(removed) => Answer::new(
            json!({"removed": removed}),
            Exit::Ok,
            if removed {
                "the provider token or its helper is removed"
            } else {
                "no provider token or helper was configured"
            },
        ),
        Err(e) => refusal(&e),
    })
}

/// `provider token show`: which backend is configured, `file` or `helper`,
/// and whether it is usable. Never the token, never the helper's argument
/// vector, and the helper is not run (spec 101 section 3.1).
pub fn token_show(home: &Path, rest: &[String]) -> Outcome {
    no_operands(rest, "usage: provider token show")?;
    let none = || {
        Answer::new(
            json!({"stored": false, "usable": false, "backend": Value::Null}),
            Exit::Ok,
            format!(
                "no provider token is stored; confined provider launches refuse until `{}`",
                provider_token::SET_COMMAND
            ),
        )
    };
    Ok(match provider_token::configured(home) {
        Ok(None) => none(),
        Ok(Some(provider_token::Backend::File)) => match provider_token::read(home) {
            Ok(_) => Answer::new(
                json!({"stored": true, "usable": true, "backend": "file"}),
                Exit::Ok,
                "a provider token is stored",
            ),
            Err(TokenError::Absent) => none(),
            Err(e) => refusal(&e),
        },
        Ok(Some(provider_token::Backend::Helper)) => {
            match provider_token::helper::read_document(home) {
                Ok(_) => Answer::new(
                    json!({"stored": true, "usable": true, "backend": "helper"}),
                    Exit::Ok,
                    "a provider token helper is configured; it is run at each launch, not here",
                ),
                Err(e) => refusal(&TokenError::from(e)),
            }
        }
        Err(e) => refusal(&e),
    })
}
