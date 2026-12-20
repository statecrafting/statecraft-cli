//! Read-only cost and outcome reports over registered chains (spec 164).

use crate::application::{Context, Response, Usage, registered};
use crate::exit::Exit;
use crate::render::Answer;
use serde_json::json;
use statecraft_run::outcome_report::{self, Report, Window};
use statecraft_run::record::Chain;
use std::path::PathBuf;

/// The accepted operands.
pub const USAGE: &str = "usage: run report <path> | --all-projects [--since <YYYY-MM-DD>] [--until <YYYY-MM-DD>] [--loop] [--json]";

/// A report request, with exactly one repository selector.
#[derive(Debug, Clone)]
pub struct Operands {
    /// A stored registration to resolve, or all registrations when absent.
    pub path: Option<PathBuf>,
    /// Inclusive bounds on each run's first record.
    pub window: Window,
    /// Include the loop invocation in group dimensions.
    pub by_loop: bool,
}

/// Parse the words following `run report`.
///
/// # Errors
/// Returns usage for an invalid selector, date or flag.
pub fn parse(rest: &[String], absolute: impl Fn(&str) -> PathBuf) -> Result<Operands, Usage> {
    let usage = || Usage(USAGE.into());
    let mut path = None;
    let mut all = false;
    let mut window = Window::default();
    let mut by_loop = false;
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--all-projects" if !all => all = true,
            "--loop" if !by_loop => by_loop = true,
            "--json" => {}
            "--since" | "--until" => {
                let value = words
                    .next()
                    .filter(|v| outcome_report::is_date(v))
                    .ok_or_else(usage)?;
                let bound = if word == "--since" {
                    &mut window.since
                } else {
                    &mut window.until
                };
                if bound.replace(value.clone()).is_some() {
                    return Err(usage());
                }
            }
            flag if flag.starts_with('-') => return Err(usage()),
            value if path.is_none() => path = Some(absolute(value)),
            _ => return Err(usage()),
        }
    }
    if path.is_some() == all {
        return Err(usage());
    }
    Ok(Operands {
        path,
        window,
        by_loop,
    })
}

/// Read registered chains and fold their recorded facts without opening a writer.
#[must_use]
pub fn report(ctx: &Context<'_>, operands: &Operands) -> Response {
    let roots = match &operands.path {
        Some(path) => match registered(ctx.registry, path) {
            Ok(root) => vec![root],
            Err(answer) => return answer,
        },
        None => ctx.registry.all().map(|r| r.root.clone()).collect(),
    };
    let mut chains = Vec::new();
    let mut states = Vec::new();
    let mut errors = Vec::new();
    for root in roots {
        let repository = root.display().to_string();
        match Chain::read(ctx.home, &root) {
            Ok((chain, _)) => {
                states.push(json!({"repository": repository, "state": "read", "tornTail": chain.torn_tail().is_some()}));
                chains.push((repository, outcome_report::facts(&chain, &operands.window)));
            }
            Err(error) => {
                let reason = error.to_string();
                errors.push(format!("{repository}: {reason}"));
                states.push(json!({"repository": repository, "state": "unreadable", "reason": reason, "tornTail": false}));
            }
        }
    }
    let exit = if errors.is_empty() {
        Exit::Ok
    } else if chains.is_empty() {
        Exit::Failed
    } else {
        Exit::Finding
    };
    let report = outcome_report::report(&chains, operands.by_loop);
    let mut summary = format!(
        "{} repositories: {} chains read, {} unreadable\n",
        states.len(),
        chains.len(),
        errors.len()
    );
    for error in errors {
        summary.push_str(&format!("{error}\n"));
    }
    summary.push_str(&render_total(&report));
    Answer::new(
        json!({
            "window": {"since": operands.window.since, "until": operands.window.until},
            "byLoop": operands.by_loop, "chains": states, "report": report
        }),
        exit,
        summary,
    )
    .erase()
}

fn usd(micro: u64) -> String {
    format!("{}.{:06}", micro / 1_000_000, micro % 1_000_000)
}

fn render_total(report: &Report) -> String {
    let m = &report.total;
    let mut lines = vec![format!("total: {} runs, {} attempts", m.runs, m.attempts)];
    for (standing, count) in &m.standings {
        lines.push(format!("{standing}: {count} runs"));
    }
    if m.cost_per_landed_change.by_catalog.is_empty() {
        lines.push(format!(
            "no metered account recorded ({} attempts credential-type-not-recorded)",
            m.not_recorded
                .get("credential-type-not-recorded")
                .unwrap_or(&0)
        ));
    }
    for cost in &m.cost_per_landed_change.by_catalog {
        lines.push(format!(
            "cost per landed change [{}]: USD {}{}",
            cost.catalog,
            usd(cost.per_landed_change_micro_usd),
            if cost.lower_bound {
                " (lower bound)"
            } else {
                ""
            }
        ));
    }
    let percent = m
        .acceptance
        .rate
        .map_or_else(|| "not-recorded".into(), |r| format!("{:.2}%", r * 100.0));
    lines.push(format!(
        "acceptance: {}/{} ({}); not-accepted-yet: {}",
        m.acceptance.accepted, m.acceptance.judged, percent, m.acceptance.not_accepted_yet
    ));
    lines.push(format!(
        "rework: {}/{}",
        m.rework.reworked, m.rework.landed_or_held
    ));
    for (standing, tokens) in &m.never_landed {
        lines.push(format!("never-landed {standing}: {} tokens (input {}, output {}, cache creation {}, cache read {}){}", tokens.total, tokens.input, tokens.output, tokens.cache_creation, tokens.cache_read, if tokens.lower_bound { " (lower bound)" } else { "" }));
    }
    for (word, count) in &m.not_recorded {
        lines.push(format!("{word}: {count}"));
    }
    if m.provider_claimed.verdicts > m.provider_claimed.without_cost {
        lines.push(format!("judges' provider-claimed USD {}: reported apart, not in any total ({} verdicts without cost)", usd(m.provider_claimed.micro_usd), m.provider_claimed.without_cost));
    } else {
        lines.push(format!("judges' provider-claimed cost: not-recorded ({} verdicts); reported apart, not in any total", m.provider_claimed.without_cost));
    }
    lines.join("\n") + "\n"
}
