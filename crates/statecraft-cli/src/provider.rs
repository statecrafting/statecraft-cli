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

fn account_refusal(error: statecraft_home::provider_account::Error) -> Answer<Value> {
    use statecraft_home::provider_account::Error;
    match error {
        Error::Token(error) => refusal(&error),
        Error::Io(_) => {
            Answer::new(json!({}), Exit::Failed, error.to_string()).with_kind(ErrorKind::Io)
        }
        Error::Refused(_) => {
            Answer::new(json!({}), Exit::Refused, error.to_string()).with_kind(ErrorKind::Refused)
        }
    }
}

fn account_answer<T: serde::Serialize>(
    result: Result<T, statecraft_home::provider_account::Error>,
) -> Answer<Value> {
    match result {
        Ok(value) => match serde_json::to_value(value) {
            Ok(value) => Answer::new(value.clone(), Exit::Ok, value.to_string()),
            Err(_) => Answer::new(
                json!({}),
                Exit::Failed,
                "account answer could not be encoded",
            )
            .with_kind(ErrorKind::Io),
        },
        Err(error) => account_refusal(error),
    }
}

fn account_word<T: serde::de::DeserializeOwned>(
    word: &str,
) -> Result<T, statecraft_home::provider_account::Error> {
    serde_json::from_value(Value::String(word.to_string())).map_err(|_| {
        statecraft_home::provider_account::Error::Refused("invalid-provider-account-option")
    })
}

fn account_now() -> String {
    use statecraft_environment::time::{Clock, SystemClock, rfc3339_utc};
    rfc3339_utc(SystemClock.now_unix())
}

/// `provider account list`: metadata, park state and headroom only.
pub fn account_list(home: &Path, rest: &[String]) -> Outcome {
    no_operands(rest, "usage: provider account list")?;
    Ok(account_answer(statecraft_home::provider_account::list(
        home,
        &account_now(),
    )))
}

/// `provider account set <label> --type <type>`: never resolves credentials.
pub fn account_set(home: &Path, rest: &[String]) -> Outcome {
    let [label, option, kind] = rest else {
        return Err("usage: provider account set <label> --type <subscription|api-key>".into());
    };
    if option != "--type" {
        return Err("usage: provider account set <label> --type <subscription|api-key>".into());
    }
    Ok(account_answer(account_word(kind).and_then(|kind| {
        statecraft_home::provider_account::set_type(home, label, kind)
            .map(|()| json!({"updated": true}))
    })))
}

/// `provider account remove <label>`: removes its credential and metadata.
pub fn account_remove(home: &Path, rest: &[String]) -> Outcome {
    let [label] = rest else {
        return Err("usage: provider account remove <label>".into());
    };
    Ok(account_answer(
        statecraft_home::provider_account::remove(home, label).map(|()| json!({"removed": true})),
    ))
}

/// `provider pool rule <rule>`: explicitly choose the pool policy.
pub fn pool_rule(home: &Path, rest: &[String]) -> Outcome {
    let [word] = rest else {
        return Err(
            "usage: provider pool rule <subscription-only|subscription-first|api-first|api-only>"
                .into(),
        );
    };
    Ok(account_answer(account_word(word).and_then(|rule| {
        statecraft_home::provider_account::set_rule(home, rule).map(|()| json!({"rule": rule}))
    })))
}

const ACCOUNT_ADD_USAGE: &str = "usage: provider account add <label> --provider <anthropic|openai> --type <subscription|api-key> [--window <duration>] [--allowance-tokens <n>] [--helper [--timeout <duration>] [--cache <duration>] -- <program> [<argument>...]]";

/// `provider account add`: credential bytes on stdin, or a helper declaration.
pub fn account_add(home: &Path, rest: &[String]) -> Outcome {
    use statecraft_home::provider_account::{self as pool, AccountSpec, Credential};
    let Some(label) = rest.first() else {
        return Err(ACCOUNT_ADD_USAGE.into());
    };
    if let Err(error) = pool::validate_label(label) {
        return Ok(account_refusal(error));
    }
    let split = rest.iter().position(|a| a == "--").unwrap_or(rest.len());
    let mut values = std::collections::BTreeMap::new();
    let mut helper = false;
    let mut options = rest[1..split].iter();
    while let Some(option) = options.next() {
        if option == "--helper" && !helper {
            helper = true;
            continue;
        }
        if ![
            "--provider",
            "--type",
            "--window",
            "--allowance-tokens",
            "--timeout",
            "--cache",
        ]
        .contains(&option.as_str())
        {
            return Err(ACCOUNT_ADD_USAGE.into());
        }
        let value = options
            .next()
            .ok_or_else(|| ACCOUNT_ADD_USAGE.to_string())?;
        if values.insert(option.as_str(), value.as_str()).is_some() {
            return Err(ACCOUNT_ADD_USAGE.into());
        }
    }
    let provider = values
        .get("--provider")
        .ok_or_else(|| ACCOUNT_ADD_USAGE.to_string())?;
    let kind = values
        .get("--type")
        .ok_or_else(|| ACCOUNT_ADD_USAGE.to_string())?;
    if helper != (split < rest.len())
        || helper && split + 1 == rest.len()
        || !helper && (values.contains_key("--timeout") || values.contains_key("--cache"))
    {
        return Err(ACCOUNT_ADD_USAGE.into());
    }
    let duration = |key: &str| {
        values
            .get(key)
            .map(|value| statecraft_run::work_order::parse_duration(value))
            .transpose()
    };
    let window = duration("--window")?;
    let timeout = duration("--timeout")?;
    let cache = duration("--cache")?;
    let allowance_tokens = values
        .get("--allowance-tokens")
        .map(|v| v.parse::<u64>())
        .transpose()
        .map_err(|_| ACCOUNT_ADD_USAGE.to_string())?;
    let metadata = (|| {
        Ok(AccountSpec {
            label: label.clone(),
            provider: account_word(provider)?,
            credential_type: account_word(kind)?,
            window,
            allowance_tokens,
        })
    })();
    let spec = match metadata {
        Ok(spec) => spec,
        Err(error) => return Ok(account_refusal(error)),
    };
    let credential = if helper {
        Credential::Helper {
            argv: rest[split + 1..].to_vec(),
            timeout,
            cache,
        }
    } else {
        let mut input = Vec::new();
        if std::io::stdin()
            .take(pool::MAX_CREDENTIAL_INPUT as u64 + 1)
            .read_to_end(&mut input)
            .is_err()
        {
            return Ok(account_refusal(pool::Error::Io(
                "standard input could not be read".into(),
            )));
        }
        let credential = Credential::file(&input);
        input.fill(0);
        match credential {
            Ok(credential) => credential,
            Err(error) => return Ok(account_refusal(error)),
        }
    };
    Ok(account_answer(pool::add(
        home,
        spec,
        credential,
        &account_now(),
    )))
}
