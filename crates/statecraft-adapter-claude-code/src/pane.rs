//! What a pane of spec 194 starts: this provider, interactive, in the
//! person's own terminal. It is no launch of spec 004: no workspace, no
//! constructed environment and no record.

/// The word a person names this tool by, and the program found on `PATH`.
pub const TOOL: &str = "claude";

/// The arguments that set the permission mode, so that no `defaultMode` of
/// the person's settings turns the prompts off unseen. `manual` is the asking
/// mode's listed name in 2.1.358; that version still takes the older
/// `default` and lists it nowhere.
pub fn args(bypass: bool) -> &'static [&'static str] {
    if bypass {
        &["--permission-mode", "bypassPermissions"]
    } else {
        &["--permission-mode", "manual"]
    }
}
