//! What a spawn of this provider consists of, as a value.
//!
//! Spec 004 section 3.9: the adapter spawns
//! `claude --print --output-format stream-json --verbose`, and **the prompt is
//! delivered on a stream and never interpolated into a command line** (spec 004
//! section 3.1).
//!
//! Nothing here spawns. [`statecraft_adapter::supervisor::supervise`] does that,
//! holds the deadline and kills descendants. This module exists so the
//! invocation is a value a run record can carry and a test can assert on, rather
//! than a string assembled at the call site where nobody can see it.

use crate::denial::{DenialMechanism, ToolRestriction};
use serde::{Deserialize, Serialize};

/// Where a refusal-bearing restriction lives in the settings document.
///
/// Section 3.4: this is the mechanism that produces a structured
/// `permission_denials` entry, and it is the only one permitted for a
/// restriction whose refusal must survive as evidence.
pub const SETTINGS_DENY_KEY: &str = "permissions.deny";

/// Where the permission mode lives in the settings document.
pub const SETTINGS_MODE_KEY: &str = "permissions.defaultMode";

/// The permission mode a managed run's settings document grants (spec 078
/// section 3.1): the session edits files and runs commands without an
/// approval prompt nobody is present to answer.
///
/// It is not what bounds the session. The confinement of spec 004 section
/// 3.18, the constructed environment and the deny floor do that, and the
/// provider applies deny rules under this mode as under any other.
pub const GRANTED_PERMISSION_MODE: &str = "bypassPermissions";

/// The flags spec 004 section 3.9 fixes for every spawn.
pub const BASE_ARGS: [&str; 4] = ["--print", "--output-format", "stream-json", "--verbose"];

/// The flag that sets the built-in tool set, whose effect the init event
/// shows (spec 089 section 3.4).
pub const TOOLS_FLAG: &str = "--tools";

/// The flag that loads no tool server but those a configuration argument
/// names; a restricted launch names none (spec 089 section 3.4).
pub const STRICT_MCP_CONFIG_FLAG: &str = "--strict-mcp-config";

/// The flag that adds a directory the provider's permission check treats as
/// it treats the working directory. A judge session is given its own session
/// directory this way and no launch is given any other (spec 103 section 3.1).
pub const ADD_DIR_FLAG: &str = "--add-dir";

/// One spawn, as a value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invocation {
    /// The program, resolved from the constructed environment's `PATH`.
    pub program: String,
    /// Its arguments. **Never carries the prompt**: see [`Invocation::args`].
    pub args: Vec<String>,
    /// The settings document, where a refusal-bearing restriction lives.
    pub settings: serde_json::Value,
    /// What was asked of the tool set, and what is known to have been applied.
    pub tool_restriction: Option<ToolRestriction>,
    /// The exact bytes the settings file receives, when a caller has bytes an
    /// observation is bound to. `None` writes [`Invocation::settings`] in
    /// serde's compact form, which is the behavior every existing caller has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_document: Option<String>,
}

impl Invocation {
    /// The invocation for one attempt.
    ///
    /// `deny` is expressed as a `permissions.deny` rule, which is the only
    /// mechanism section 3.4 permits for a restriction whose refusal must be
    /// evidence. `max_turns` is the `turn-limit` token, whose basis was measured
    /// with `--max-turns 1`.
    pub fn new(program: &str, deny: &[String], max_turns: Option<u32>) -> Self {
        let mut args: Vec<String> = BASE_ARGS.iter().map(|a| (*a).to_string()).collect();
        if let Some(turns) = max_turns {
            args.push("--max-turns".to_string());
            args.push(turns.to_string());
        }
        Self {
            program: program.to_string(),
            args,
            settings: serde_json::json!({ "permissions": { "deny": deny } }),
            tool_restriction: Some(ToolRestriction::observed(
                DenialMechanism::PermissionDenyRule,
                deny.to_vec(),
                Vec::new(),
            )),
            settings_document: None,
        }
    }

    /// Register hooks in this invocation's settings, beside its deny rules.
    ///
    /// `hooks` is the provider's own `hooks` settings value, event name to
    /// matcher groups. Spec 004 section 5, 2026-09-22: spec 002 section 3.32
    /// rule 25 supplies a managed run's startup hook and admission gate this
    /// way, per invocation, rather than relying on a registration in the
    /// operator's home. It replaces any hooks set before, and must be called
    /// before [`Invocation::with_settings_document`], whose bytes must parse to
    /// the settings including these.
    pub fn with_hooks(mut self, hooks: serde_json::Value) -> Self {
        self.settings["hooks"] = hooks;
        self
    }

    /// Deliver these exact settings bytes rather than a serialization of
    /// [`Invocation::settings`].
    ///
    /// Spec 002 section 3.29 rule 4 binds an observation to the settings
    /// payload **by digest**, so a session that is to be covered by an
    /// observation has to receive the bytes the observation was made with, not
    /// an equivalent document formatted differently. The document must parse
    /// to the settings this invocation already carries, so the value its deny
    /// rules are read from and the bytes the child reads cannot disagree.
    ///
    /// One difference is admitted, and adopted rather than ignored. Spec 078
    /// section 3.2 has the grant carried only by the document a managed run
    /// builds, so the document is where this invocation learns of it: a
    /// document that is these settings plus [`SETTINGS_MODE_KEY`] with the
    /// value [`GRANTED_PERMISSION_MODE`] makes that mode part of
    /// [`Invocation::settings`]. Any other mode, and any other difference, is
    /// refused as before.
    pub fn with_settings_document(mut self, document: String) -> Result<Self, String> {
        let parsed: serde_json::Value = serde_json::from_str(&document)
            .map_err(|e| format!("the settings document is not JSON: {e}"))?;
        if parsed != self.settings {
            let mut granted = self.settings.clone();
            granted["permissions"]["defaultMode"] = serde_json::json!(GRANTED_PERMISSION_MODE);
            if parsed != granted {
                return Err(format!(
                    "the settings document {parsed} is not the settings {} this invocation \
                     carries, with or without the granted {SETTINGS_MODE_KEY} \
                     `{GRANTED_PERMISSION_MODE}`",
                    self.settings
                ));
            }
            self.settings = granted;
        }
        self.settings_document = Some(document);
        Ok(self)
    }

    /// The permission mode this invocation's settings grant, where they grant
    /// one (spec 078 section 3.1). `None` for the floor alone, which is what
    /// an unmanaged session and a qualification control are given.
    pub fn granted_mode(&self) -> Option<&str> {
        self.settings["permissions"]["defaultMode"].as_str()
    }

    /// Restrict this invocation to `classes`' reading tools (spec 089
    /// section 3.3): [`TOOLS_FLAG`] with the reading class, comma
    /// separated, and [`STRICT_MCP_CONFIG_FLAG`], so the init event reports
    /// exactly the tools the session was given and no configured tool server
    /// adds one. No `--allowedTools` and no `--disallowedTools`: spec 004
    /// section 3.12 measured the allowlist leaving the tool set whole. The
    /// request it is launched with must be
    /// [`statecraft_adapter::protocol::Request::restrict_to_reading`]'s.
    #[must_use]
    pub fn restricted_to_reading(
        mut self,
        classes: &statecraft_adapter::capabilities::ToolClasses,
    ) -> Self {
        self.args.push(TOOLS_FLAG.to_string());
        self.args.push(classes.reading.join(","));
        self.args.push(STRICT_MCP_CONFIG_FLAG.to_string());
        self
    }

    /// Add `directory` to the directories the provider's permission check
    /// treats as it treats the working directory: [`ADD_DIR_FLAG`] and the
    /// path, as given. An argument, never a settings key, so the settings
    /// document and its permission mode are untouched (spec 103 section 3.1).
    /// Only a judge session's launch calls this (section 3.4 there).
    #[must_use]
    pub fn with_additional_directory(mut self, directory: &std::path::Path) -> Self {
        self.args.push(ADD_DIR_FLAG.to_string());
        self.args.push(directory.display().to_string());
        self
    }

    /// The directories this invocation adds, in order.
    pub fn additional_directories(&self) -> Vec<&str> {
        self.args
            .windows(2)
            .filter(|pair| pair[0] == ADD_DIR_FLAG)
            .map(|pair| pair[1].as_str())
            .collect()
    }

    /// Whether this invocation sets the built-in tool set, as a restricted
    /// launch's does.
    pub fn is_restricted(&self) -> bool {
        self.args
            .iter()
            .any(|a| a == TOOLS_FLAG || a.starts_with("--tools="))
    }

    /// The arguments, borrowed for a supervisor call.
    pub fn args(&self) -> Vec<&str> {
        self.args.iter().map(String::as_str).collect()
    }

    /// The deny rules this invocation carries.
    pub fn deny_rules(&self) -> Vec<String> {
        self.settings["permissions"]["deny"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stream_json_flags_are_fixed_by_the_spec_and_always_present() {
        let i = Invocation::new("claude", &[], None);
        assert_eq!(
            i.args[..4],
            ["--print", "--output-format", "stream-json", "--verbose"]
        );
    }

    #[test]
    fn a_turn_limit_is_a_flag_and_its_absence_adds_nothing() {
        assert!(
            !Invocation::new("claude", &[], None)
                .args
                .contains(&"--max-turns".to_string())
        );
        let capped = Invocation::new("claude", &[], Some(1));
        assert_eq!(capped.args[4..], ["--max-turns", "1"]);
    }

    #[test]
    fn a_denial_goes_in_the_settings_document_and_never_on_the_command_line() {
        let i = Invocation::new("claude", &["Bash(echo:*)".to_string()], None);
        assert_eq!(i.deny_rules(), ["Bash(echo:*)"]);
        // Section 3.4: tool-set removal is never used for a refusal that must
        // survive, so no `--disallowedTools` is ever built here.
        assert!(!i.args.iter().any(|a| a.contains("disallowedTools")));
        assert!(!i.args.iter().any(|a| a.contains("Bash")));
    }

    #[test]
    fn no_prompt_can_reach_the_argument_vector() {
        // There is no parameter for one, which is the assertion. The prompt
        // rides on `Request::prompt` and the supervisor writes it to stdin.
        let i = Invocation::new("claude", &["Bash".to_string()], Some(3));
        let joined = i.args.join(" ");
        assert!(!joined.contains("prompt"));
        assert_eq!(i.args.len(), 6);
    }

    #[test]
    fn hooks_join_the_deny_rules_and_the_document_must_carry_both() {
        let hooks = serde_json::json!({"SessionStart": [{"matcher": "startup",
            "hooks": [{"type": "command", "command": "/x/hook.sh"}]}]});
        let invocation =
            Invocation::new("claude", &["Bash(x*)".to_string()], None).with_hooks(hooks.clone());
        assert_eq!(invocation.settings["hooks"], hooks);
        assert_eq!(invocation.deny_rules(), ["Bash(x*)"]);
        // The floor alone is no longer this invocation's settings.
        let floor_only = r#"{"permissions":{"deny":["Bash(x*)"]}}"#.to_string();
        assert!(
            invocation
                .clone()
                .with_settings_document(floor_only)
                .is_err()
        );
        let both = serde_json::to_string(&invocation.settings).unwrap();
        assert!(invocation.with_settings_document(both).is_ok());
    }

    #[test]
    fn a_settings_document_must_be_the_settings_the_invocation_carries() {
        let rules = ["Bash(echo:*)".to_string()];
        let i = Invocation::new("claude", &rules, None);
        let pretty = format!("{}\n", serde_json::to_string_pretty(&i.settings).unwrap());
        let with = i.clone().with_settings_document(pretty.clone()).unwrap();
        assert_eq!(with.settings_document.as_deref(), Some(pretty.as_str()));
        assert_eq!(with.deny_rules(), rules);
        assert!(i.clone().with_settings_document("{}".into()).is_err());
        assert!(i.with_settings_document("not json".into()).is_err());
    }

    /// Spec 078 section 3.2: the grant reaches an invocation in a managed
    /// run's document and nowhere else, and only as the one granted mode.
    #[test]
    fn the_grant_is_adopted_from_the_document_and_no_other_mode_is() {
        let rules = ["Bash(echo:*)".to_string()];
        let floor = Invocation::new("claude", &rules, None);
        assert_eq!(floor.granted_mode(), None);
        let document = |mode: &str| {
            serde_json::json!({"permissions": {"deny": rules, "defaultMode": mode}}).to_string()
        };
        let granted = floor
            .clone()
            .with_settings_document(document(GRANTED_PERMISSION_MODE))
            .unwrap();
        assert_eq!(granted.granted_mode(), Some(GRANTED_PERMISSION_MODE));
        assert_eq!(granted.deny_rules(), rules);
        assert_eq!(
            granted.settings,
            serde_json::from_str::<serde_json::Value>(granted.settings_document.as_ref().unwrap())
                .unwrap()
        );
        for other in ["acceptEdits", "default", "plan", ""] {
            assert!(
                floor
                    .clone()
                    .with_settings_document(document(other))
                    .is_err(),
                "{other}"
            );
        }
        // The grant beside different deny rules is still a different document.
        let other_rules =
            r#"{"permissions":{"deny":["Bash(x*)"],"defaultMode":"bypassPermissions"}}"#;
        assert!(floor.with_settings_document(other_rules.into()).is_err());
    }

    /// Spec 089 V-1: a restricted launch carries the reading class as its
    /// built-in tool set and no configured tool server, and no allowlist or
    /// removal flag.
    #[test]
    fn restricted_launch_carries_the_reading_class_and_no_tool_server() {
        let classes = crate::capabilities::tool_classes();
        let plain = Invocation::new("claude", &["Bash(x*)".to_string()], Some(2));
        assert!(!plain.is_restricted());
        let i = plain.clone().restricted_to_reading(&classes);
        assert!(i.is_restricted());
        assert_eq!(i.args[..plain.args.len()], plain.args[..]);
        assert_eq!(
            i.args[plain.args.len()..],
            ["--tools", "Read,Glob,Grep", "--strict-mcp-config"]
        );
        assert!(
            !i.args
                .iter()
                .any(|a| a.contains("allowedTools") || a.contains("disallowedTools"))
        );
        // The floor stays a deny rule in the settings document.
        assert_eq!(i.deny_rules(), ["Bash(x*)"]);
    }

    /// Spec 089 section 3.3 rule 3: the restricted request requires
    /// `tool-allowlist`, which this manifest declares, so it passes
    /// preflight; a manifest without the token is refused before spawn.
    #[test]
    fn restricted_launch_requires_tool_allowlist_of_the_manifest() {
        use statecraft_adapter::capability::{Capability, Requested, negotiate};
        let mut requested = Requested::none();
        requested.required.push(Capability::ToolAllowlist);
        let ours = negotiate(&requested, &crate::capabilities::supported());
        assert!(ours.missing_required.is_empty());
        let without = negotiate(&requested, &[Capability::TurnLimit]);
        assert_eq!(without.missing_required, [Capability::ToolAllowlist]);
    }

    /// Spec 103 sections 3.1 and 3.4: a plain invocation and one restricted
    /// to reading add no directory; the builder adds exactly the one it is
    /// given, as an argument after the restriction, and leaves the settings
    /// and their permission mode as they were.
    #[test]
    fn judge_grant_names_one_directory_and_no_other_launch_carries_one() {
        let classes = crate::capabilities::tool_classes();
        let plain = Invocation::new("claude", &["Bash(x*)".to_string()], None);
        let restricted = plain.clone().restricted_to_reading(&classes);
        for i in [&plain, &restricted] {
            assert!(i.additional_directories().is_empty(), "{:?}", i.args);
            assert!(!i.args.iter().any(|a| a.starts_with(ADD_DIR_FLAG)));
        }
        let directory = std::path::Path::new("/h/exchange/judges/spec-conformance.1.7");
        let granted = restricted.clone().with_additional_directory(directory);
        assert_eq!(
            granted.additional_directories(),
            ["/h/exchange/judges/spec-conformance.1.7"]
        );
        assert_eq!(granted.args[..restricted.args.len()], restricted.args[..]);
        assert_eq!(
            granted.args[restricted.args.len()..],
            ["--add-dir", "/h/exchange/judges/spec-conformance.1.7"]
        );
        assert!(granted.is_restricted());
        assert_eq!(granted.settings, restricted.settings);
        assert_eq!(granted.granted_mode(), None);
    }

    #[test]
    fn an_invocations_applied_tool_set_starts_not_recorded() {
        let i = Invocation::new("claude", &["Bash".to_string()], None);
        let r = i.tool_restriction.unwrap();
        assert_eq!(r.mechanism, DenialMechanism::PermissionDenyRule);
        assert!(r.removal_took_effect().is_none());
    }
}
