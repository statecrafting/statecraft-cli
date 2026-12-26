//! What this binary does as a pane's hook (spec 194 sections 3.4 and 3.5, spec
//! 200): read the tool's document, tell the worker, and print a decision when
//! the document asks for one.
//!
//! It is no verb. The tool starts it, with a document on its standard input
//! and a prompt on the person's screen, and takes any output for an answer. So
//! everything but a decision, a fault included, is no output and exit 0.

use crate::host_key::the_host_dir;
use serde_json::Value;
use statecraft_adapter_claude_code::pane;
use statecraft_adapter_claude_code::pane_hook::{self, Event};
use statecraft_host::dir::HostDir;
use statecraft_host::questions::{self, Ask, Decision, LIMIT, Message};
use std::io::Read;
use std::time::Duration;

/// The word that starts it, followed by the tool's and the pane's id.
pub const WORD: &str = "__pane_hook";

/// The longest document read. A longer one is cut, so it does not parse.
const MAX_DOCUMENT: u64 = 16 * 1024 * 1024;

/// How much longer than a question's limit it waits: the worker ends it first.
const MARGIN: Duration = Duration::from_secs(10);

/// The document to print, or `None` to print nothing.
pub fn answer(tool: &str, id: &str, document: impl Read) -> Option<Value> {
    if tool != pane::TOOL {
        return None;
    }
    let mut bytes = Vec::new();
    document.take(MAX_DOCUMENT).read_to_end(&mut bytes).ok()?;
    let event = pane_hook::event(&bytes)?;
    let dir = HostDir::new(the_host_dir().ok()?);
    let call = |(tool, input)| Ask {
        pane: id.to_owned(),
        tool,
        input,
    };
    let signal = match event {
        Event::Asked(asked) => {
            let decision = questions::ask(&dir, call(asked), LIMIT + MARGIN)?;
            return Some(pane_hook::answer(decision == Decision::Allow));
        }
        Event::Finished(ended) => Message::Finished(call(ended)),
        Event::Over => Message::Over(id.to_owned()),
    };
    questions::signal(&dir, &signal);
    None
}
