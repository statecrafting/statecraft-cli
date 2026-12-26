//! What a pane of spec 194 starts: this provider, interactive, in the
//! person's own terminal. It is no launch of spec 055: no run home and no
//! hook query.

/// The word a person names this tool by, and the program found on `PATH`.
pub const TOOL: &str = "codex";

/// The arguments that set approvals and sandbox, so that neither
/// `approval_policy` nor `sandbox_mode` of the person's configuration turns
/// the prompts off unseen. With `bypass` nothing asks, and the workspace
/// sandbox stays. The flags are those codex-cli 0.180.0 lists.
pub fn args(bypass: bool) -> &'static [&'static str] {
    if bypass {
        &[
            "--ask-for-approval",
            "never",
            "--sandbox",
            "workspace-write",
        ]
    } else {
        &[
            "--ask-for-approval",
            "on-request",
            "--sandbox",
            "workspace-write",
        ]
    }
}
