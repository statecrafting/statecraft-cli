//! Append-only usage accounting and declared-window parking.
use super::*;
use statecraft_run::usage::{Cost, ModelTotals, Usage};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::OpenOptionsExt;

/// One concluded attempt; never includes the account label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Line {
    /// Outcome time.
    pub at: String,
    /// Random account identity, or `default`.
    pub reference: String,
    /// Accounting class at placement.
    pub credential_type: CredentialType,
    /// Observed tokens and request totals by model.
    pub tokens: BTreeMap<String, ModelTotals>,
    /// Sum of per-model request counts plus rejected provider requests.
    pub requests: u64,
    /// Provider 429 count, not gateway refusals.
    pub rate_limited_requests: u64,
    /// Only API-key ledger lines carry priced cost and catalog identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
    /// Subscription window containing the outcome, when declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_start: Option<String>,
}

/// Account a snapshot without changing the caller's Usage. Part B omits
/// outcome cost for subscriptions; only API-key ledger lines retain it.
/// Requests are the existing per-model counts plus provider rejections.
pub fn line_for(placement: &Placement, usage: &Usage, at: &str) -> Result<Line, Error> {
    let instant = time::parse(at)?;
    let window_start = if placement.credential_type == CredentialType::Subscription {
        placement
            .window_bounds(instant)?
            .map(|(start, _)| time::format(start))
            .transpose()?
    } else {
        None
    };
    Ok(Line {
        at: at.into(),
        reference: placement.reference.clone(),
        credential_type: placement.credential_type,
        tokens: usage.models.clone(),
        requests: usage
            .models
            .values()
            .map(|m| m.requests)
            .chain(usage.rejected_requests.values().copied())
            .fold(0, u64::saturating_add),
        rate_limited_requests: usage.rate_limited_requests,
        cost: if placement.credential_type == CredentialType::ApiKey {
            usage.cost.clone()
        } else {
            None
        },
        window_start,
    })
}

fn validate_line(line: &Line) -> Result<(), Error> {
    time::parse(&line.at)?;
    if line.reference != "default"
        && (line.reference.len() != 32
            || !line
                .reference
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    {
        return Err(Error::Refused("invalid-account-reference"));
    }
    if line.credential_type != CredentialType::ApiKey && line.cost.is_some()
        || line.credential_type != CredentialType::Subscription && line.window_start.is_some()
        || line.credential_type == CredentialType::NotRecorded && line.reference != "default"
    {
        return Err(Error::Refused("invalid-account-ledger-line"));
    }
    if let Some(start) = &line.window_start {
        time::parse(start)?;
    }
    Ok(())
}

/// Append one validated JSON line to the owner-only ledger.
pub fn ledger_append(home: &Path, line: &Line) -> Result<(), Error> {
    validate_line(line)?;
    storage::root(home, true)?;
    let path = crate::Layout::new(home)
        .provider_accounts_dir()
        .join("ledger.jsonl");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    storage::safe_file(&file)?;
    let mut bytes =
        serde_json::to_vec(line).map_err(|_| Error::Refused("invalid-account-ledger-line"))?;
    bytes.push(b'\n');
    // The append descriptor prevents overwriting an earlier outcome.
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}

pub(super) fn lines(home: &Path) -> Result<Vec<Line>, Error> {
    storage::root(home, false)?;
    let Some(file) = storage::open(
        &crate::Layout::new(home)
            .provider_accounts_dir()
            .join("ledger.jsonl"),
    )?
    else {
        return Ok(Vec::new());
    };
    BufReader::new(file)
        .lines()
        .map(|text| {
            let line: Line = serde_json::from_str(&text?)
                .map_err(|_| Error::Refused("invalid-account-ledger-line"))?;
            validate_line(&line)?;
            Ok(line)
        })
        .collect()
}

/// Observed account usage within the current declared window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Utilisation {
    /// All token classes summed.
    pub tokens: u64,
    /// Recorded requests.
    pub requests: u64,
    /// API-key cost summed across recorded outcomes, when applicable.
    pub cost_micro_usd: Option<u64>,
}

/// A subscription counts only its current window; an API key sums its cost.
/// Without a declared window, subscription headroom remains not-recorded.
pub fn utilisation(home: &Path, account: &Account, now: &str) -> Result<Utilisation, Error> {
    let now = time::parse(now)?;
    let window = time::window(account, now)?;
    let mut total = Utilisation {
        cost_micro_usd: (account.credential_type == CredentialType::ApiKey).then_some(0),
        ..Utilisation::default()
    };
    for line in lines(home)?
        .into_iter()
        .filter(|l| l.reference == account.reference)
    {
        let at = time::parse(&line.at)?;
        if at > now || window.is_some_and(|(start, end)| at < start || at >= end) {
            continue;
        }
        total.tokens = total.tokens.saturating_add(
            line.tokens
                .values()
                .map(ModelTotals::tokens)
                .fold(0, u64::saturating_add),
        );
        total.requests = total.requests.saturating_add(line.requests);
        if let (Some(cost), Some(sum)) = (line.cost, &mut total.cost_micro_usd) {
            *sum = sum.saturating_add(cost.micro_usd);
        }
    }
    Ok(total)
}

/// Declared allowance less utilisation, or the explicit park/unknown state.
pub fn headroom(home: &Path, account: &Account, now: &str) -> Result<Headroom, Error> {
    if let Some(until) = parked(home, account, now)? {
        return Ok(Headroom::Parked { until });
    }
    match account.allowance_tokens {
        Some(allowance) => Ok(Headroom::Tokens(
            allowance.saturating_sub(utilisation(home, account, now)?.tokens),
        )),
        None => Ok(Headroom::Unknown("not-recorded".into())),
    }
}

/// Park through the containing window's end, or for fifteen minutes.
/// The untyped default is never parked. Repeated observations cannot shorten a park.
pub fn park(home: &Path, label_or_reference: &str, at: &str) -> Result<(), Error> {
    let instant = time::parse(at)?;
    let account = accounts(home)?
        .into_iter()
        .find(|a| a.label == label_or_reference || a.reference == label_or_reference)
        .ok_or(Error::Refused("no-such-account"))?;
    if account.credential_type == CredentialType::NotRecorded {
        return Ok(());
    }
    let until =
        time::window(&account, instant)?.map_or(time::fifteen_minutes(instant), |(_, end)| end);
    let path = storage::dir(home, &account.label)?.join("park.json");
    let old: Option<ParkEnd> = storage::read(&path)?;
    let until = old
        .map(|p| time::parse(&p.until))
        .transpose()?
        .map_or(until, |old| old.max(until));
    storage::write(
        &path,
        &ParkEnd {
            until: time::format(until)?,
        },
        false,
    )
}

/// Current park end, absent after expiry and always absent for the untyped default.
pub fn parked(home: &Path, account: &Account, now: &str) -> Result<Option<String>, Error> {
    let now = time::parse(now)?;
    if account.credential_type == CredentialType::NotRecorded {
        return Ok(None);
    }
    let path = storage::dir(home, &account.label)?.join("park.json");
    let Some(park): Option<ParkEnd> = storage::read(&path)? else {
        return Ok(None);
    };
    Ok((time::parse(&park.until)? > now).then_some(park.until))
}
