//! What an adapter declares it can do beside the six tokens (spec 047).
//!
//! The six tokens of [`crate::capability`] describe what a provider can assert
//! about a session. A caller also decides things the tokens do not cover:
//! whether the provider's stream can be captured by spec 013's sidecar,
//! whether it runs repository hooks in non-interactive mode, whether it can be
//! routed through a reserved loopback endpoint, whether it takes a per-run
//! configuration directory (spec 042), whether it reads a settings document
//! from a supplied path, which init field reports its version, and which of
//! its tools read, write and execute (spec 089), and what its provider does
//! with a gate hook that fails without answering (spec 099). Each of those is a field of
//! [`AdapterCapabilities`], and a caller reads the field instead of asking
//! which adapter it holds.
//!
//! **Nothing defaults** (section 3.1). A declaration written in Rust is a
//! struct literal, so the compiler refuses one with a field missing; a
//! declaration supplied as data goes through [`register`], which refuses an
//! unset field by name. There is no `Default`, because the first adapter's
//! behaviour is exactly what a second must not inherit by accident.
//!
//! Section 3.3 is the other half, shaped like spec 004 section 3.3: a field a
//! run **requires** and the adapter declares `false` refuses before spawn
//! with the stable reason [`REASON`], naming the field; a field a run only
//! **prefers** degrades, and the degradation is recorded. Adding a field is an
//! amendment, as adding a token is.

use crate::witness::posture::Requirement;
use serde::{Deserialize, Serialize};

/// The stable reason of a refusal for an undeclared capability field.
pub const REASON: &str = "capability-undeclared";

/// One adapter's capability declaration (spec 047 section 3.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdapterCapabilities {
    /// Its provider stream can be captured by spec 013's sidecar.
    pub stream_witness: bool,
    /// Its provider runs repository hooks in non-interactive mode and reports
    /// a blocked action as an event.
    pub print_mode_hooks: bool,
    /// Its provider can be routed through a loopback endpoint the supervisor
    /// reserves.
    pub wire_sidecar: bool,
    /// It accepts a per-run configuration directory (spec 042) instead of the
    /// user's global one.
    pub per_run_config_dir: bool,
    /// It reads a settings document from a file path the supervisor supplies.
    pub settings_file_transport: bool,
    /// The init field it reports the provider version in, or none.
    pub version_field: Option<String>,
    /// Its provider's tools by what a call of each can do, or none (spec 089
    /// section 3.1).
    pub tool_classes: Option<ToolClasses>,
    /// What its provider does with a gate hook that fails without answering,
    /// as a capture measured it for one provider version, or none (spec 099
    /// section 3.3).
    pub hook_failure: Option<HookFailure>,
}

/// What a provider did with a gate hook that failed without answering
/// (spec 099 section 3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookFailureAnswer {
    /// The provider withheld the call.
    Blocks,
    /// The provider ran the call.
    Proceeds,
}

/// The provider's treatment of a failed gate hook, for the one provider
/// version a capture under spec 052's rules measured it on (spec 099 section
/// 3.3). Each answer comes from that capture, never from documentation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HookFailure {
    /// The provider version the capture was taken on, as its `--version`
    /// line leads with it.
    pub provider_version: String,
    /// The committed capture the answers are read from.
    pub capture: String,
    /// A gate hook that exits non-zero with a code other than the blocking
    /// one.
    pub non_blocking_exit: HookFailureAnswer,
    /// A gate hook the provider ends at its own hook timeout.
    pub timeout: HookFailureAnswer,
    /// A gate hook whose program is missing or not executable.
    pub not_started: HookFailureAnswer,
}

/// The reason a run that relies on a gate is refused for a provider whose
/// treatment of a failed gate hook is unmeasured (spec 099 section 3.3).
pub const HOOK_FAILURE_UNMEASURED: &str = "hook-failure-unmeasured";

/// A run relies on a gate beyond startup admission and the adapter's
/// declaration does not say, for the provider version, what a failed gate
/// hook does (spec 099 section 3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookFailureUnmeasured {
    /// The adapter. Named, never compared.
    pub adapter: String,
    /// The provider version the run would start, where it is known.
    pub provider_version: Option<String>,
    /// The version the declaration was measured on, where it declares one.
    pub measured: Option<String>,
}

impl std::fmt::Display for HookFailureUnmeasured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (&self.measured, &self.provider_version) {
            (None, _) => write!(
                f,
                "{HOOK_FAILURE_UNMEASURED}: adapter {} declares no `hook_failure`: no capture \
                 measures what its provider does with a gate hook that exits non-zero, is ended \
                 at its timeout, or cannot be started, so a run that relies on a gate is refused \
                 (spec 099 section 3.3)",
                self.adapter
            ),
            (Some(measured), version) => write!(
                f,
                "{HOOK_FAILURE_UNMEASURED}: adapter {}'s `hook_failure` was captured on provider \
                 version {measured} and this run would start {}; no capture measures that \
                 version, so a run that relies on a gate is refused (spec 099 section 3.3)",
                self.adapter,
                version.as_deref().unwrap_or("an unknown version")
            ),
        }
    }
}

impl std::error::Error for HookFailureUnmeasured {}

/// What a call of one tool can do (spec 089 section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolClass {
    /// Changes nothing outside the session: no file, no process, no remote
    /// state.
    Reading,
    /// Writes a file the call names by path, and does nothing else.
    Writing,
    /// Can run a program, start a process, reach a remote service or change
    /// state by any means other than a named file.
    Executing,
}

/// The reason a session restricted to the reading class fails when the tools
/// it was given are not all reading tools (spec 089 section 3.3).
pub const TOOL_SET_EXCEEDED: &str = "tool-set-exceeded";

/// The most offending tool names a [`ToolSetExceeded`] carries.
pub const OFFENDING_LIMIT: usize = 32;

/// An adapter's tools in three classes, each name as the provider's init
/// event reports it (spec 089 section 3.1). A tool named in no list is
/// [`ToolClass::Executing`]: see [`ToolClasses::class_of`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolClasses {
    /// Tools a call of which changes nothing outside the session.
    pub reading: Vec<String>,
    /// Tools that write a file the call names, and do nothing else.
    pub writing: Vec<String>,
    /// Tools that can do anything else.
    pub executing: Vec<String>,
}

impl ToolClasses {
    /// The class of a tool, by its name. A name in no list is executing
    /// (spec 089 section 3.2, invariant I-1): a tool a provider gained since
    /// the measurement, or one a configured tool server offers, can neither
    /// be admitted as reading in `ask` mode nor offered to a session
    /// restricted to reading.
    #[must_use]
    pub fn class_of(&self, tool: &str) -> ToolClass {
        let named = |list: &[String]| list.iter().any(|t| t == tool);
        if named(&self.reading) {
            ToolClass::Reading
        } else if named(&self.writing) {
            ToolClass::Writing
        } else {
            ToolClass::Executing
        }
    }

    /// Check the tools a session restricted to the reading class was given,
    /// as its init event reports them (spec 089 section 3.3).
    ///
    /// # Errors
    ///
    /// [`ToolSetExceeded`] when `given` is absent or names a tool that is not
    /// in the reading class, with the offending names sorted, deduplicated
    /// and at most [`OFFENDING_LIMIT`] of them.
    pub fn check_restricted(&self, given: Option<&[String]>) -> Result<(), ToolSetExceeded> {
        let Some(given) = given else {
            return Err(ToolSetExceeded {
                offending: Vec::new(),
                omitted: 0,
                absent: true,
            });
        };
        let offending: std::collections::BTreeSet<&str> = given
            .iter()
            .map(String::as_str)
            .filter(|t| self.class_of(t) != ToolClass::Reading)
            .collect();
        if offending.is_empty() {
            return Ok(());
        }
        Err(ToolSetExceeded {
            offending: offending
                .iter()
                .take(OFFENDING_LIMIT)
                .map(|t| (*t).to_string())
                .collect(),
            omitted: offending.len().saturating_sub(OFFENDING_LIMIT),
            absent: false,
        })
    }

    /// What registration refuses in a set of classes: a name that is empty,
    /// or one named twice, within a list or across two.
    fn refusal(&self) -> Option<String> {
        let mut seen: std::collections::BTreeMap<&str, &str> = std::collections::BTreeMap::new();
        for (class, list) in [
            ("reading", &self.reading),
            ("writing", &self.writing),
            ("executing", &self.executing),
        ] {
            for tool in list {
                if tool.is_empty() {
                    return Some(format!("`{class}` names an empty tool name"));
                }
                if let Some(first) = seen.insert(tool, class) {
                    return Some(if first == class {
                        format!("`{class}` names the tool `{tool}` twice")
                    } else {
                        format!("the tool `{tool}` is named in both `{first}` and `{class}`")
                    });
                }
            }
        }
        None
    }
}

/// A session restricted to the reading class was given more (spec 089
/// section 3.3). The session is stopped and has no result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSetExceeded {
    /// The tools outside the reading class, sorted, at most
    /// [`OFFENDING_LIMIT`].
    pub offending: Vec<String>,
    /// How many more offending names there were than [`OFFENDING_LIMIT`].
    pub omitted: usize,
    /// The init event carried no tool set, so nothing shows what the session
    /// was given.
    pub absent: bool,
}

impl std::fmt::Display for ToolSetExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.absent {
            return write!(
                f,
                "{TOOL_SET_EXCEEDED}: the init event of a session restricted to its reading \
                 tools carries no tool set; stopped (spec 089 section 3.3)"
            );
        }
        write!(
            f,
            "{TOOL_SET_EXCEEDED}: a session restricted to its reading tools was given {}",
            self.offending.join(", ")
        )?;
        if self.omitted > 0 {
            write!(f, " and {} more", self.omitted)?;
        }
        write!(f, "; stopped (spec 089 section 3.3)")
    }
}

impl std::error::Error for ToolSetExceeded {}

/// One field of [`AdapterCapabilities`], as a caller names what it needs.
/// Serialized as a string enum value, so kebab-case (spec 006 section 5,
/// 2026-09-25): `stream_witness` is written `stream-witness`; [`Field::name`]
/// is the spec's own spelling, used in messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    /// [`AdapterCapabilities::stream_witness`].
    StreamWitness,
    /// [`AdapterCapabilities::print_mode_hooks`].
    PrintModeHooks,
    /// [`AdapterCapabilities::wire_sidecar`].
    WireSidecar,
    /// [`AdapterCapabilities::per_run_config_dir`].
    PerRunConfigDir,
    /// [`AdapterCapabilities::settings_file_transport`].
    SettingsFileTransport,
    /// [`AdapterCapabilities::version_field`], declared when it names a field.
    VersionField,
    /// [`AdapterCapabilities::tool_classes`], declared when it is not none.
    ToolClasses,
    /// [`AdapterCapabilities::hook_failure`], declared when it is not none.
    HookFailure,
}

impl Field {
    /// Every field, in the order section 3.1 lists them.
    pub const ALL: [Field; 8] = [
        Field::StreamWitness,
        Field::PrintModeHooks,
        Field::WireSidecar,
        Field::PerRunConfigDir,
        Field::SettingsFileTransport,
        Field::VersionField,
        Field::ToolClasses,
        Field::HookFailure,
    ];

    /// The field as spec 047 writes it, and as a refusal names it.
    pub fn name(self) -> &'static str {
        match self {
            Field::StreamWitness => "stream_witness",
            Field::PrintModeHooks => "print_mode_hooks",
            Field::WireSidecar => "wire_sidecar",
            Field::PerRunConfigDir => "per_run_config_dir",
            Field::SettingsFileTransport => "settings_file_transport",
            Field::VersionField => "version_field",
            Field::ToolClasses => "tool_classes",
            Field::HookFailure => "hook_failure",
        }
    }

    /// The key a declaration supplied as data spells it with.
    pub fn key(self) -> &'static str {
        match self {
            Field::StreamWitness => "streamWitness",
            Field::PrintModeHooks => "printModeHooks",
            Field::WireSidecar => "wireSidecar",
            Field::PerRunConfigDir => "perRunConfigDir",
            Field::SettingsFileTransport => "settingsFileTransport",
            Field::VersionField => "versionField",
            Field::ToolClasses => "toolClasses",
            Field::HookFailure => "hookFailure",
        }
    }
}

impl AdapterCapabilities {
    /// Whether the declaration says the adapter can do what `field` names.
    pub fn declares(&self, field: Field) -> bool {
        match field {
            Field::StreamWitness => self.stream_witness,
            Field::PrintModeHooks => self.print_mode_hooks,
            Field::WireSidecar => self.wire_sidecar,
            Field::PerRunConfigDir => self.per_run_config_dir,
            Field::SettingsFileTransport => self.settings_file_transport,
            Field::VersionField => self.version_field.is_some(),
            Field::ToolClasses => self.tool_classes.is_some(),
            Field::HookFailure => self.hook_failure.is_some(),
        }
    }

    /// What the provider does with a failed gate hook, for a run that relies
    /// on a gate beyond startup admission (spec 099 section 3.3). Before the
    /// provider version is known, `provider_version` is `None` and only the
    /// member's presence is required; once the launch has probed it, the
    /// measurement must be of that version.
    ///
    /// # Errors
    ///
    /// [`HookFailureUnmeasured`] when the declaration has no `hook_failure`,
    /// or one captured on another provider version.
    pub fn require_hook_failure(
        &self,
        adapter: &str,
        provider_version: Option<&str>,
    ) -> Result<&HookFailure, HookFailureUnmeasured> {
        let refused = |measured: Option<String>| HookFailureUnmeasured {
            adapter: adapter.to_string(),
            provider_version: provider_version.map(str::to_string),
            measured,
        };
        let Some(declared) = &self.hook_failure else {
            return Err(refused(None));
        };
        match provider_version.map(|v| v.split_whitespace().next().unwrap_or_default()) {
            Some(version) if version != declared.provider_version => {
                Err(refused(Some(declared.provider_version.clone())))
            }
            _ => Ok(declared),
        }
    }

    /// The tool classes, for a caller that needs them (spec 089 section 3.2).
    ///
    /// # Errors
    ///
    /// The [`REASON`] refusal naming `tool_classes`, before spawn, when the
    /// adapter declares none.
    pub fn require_tool_classes(&self, adapter: &str) -> Result<&ToolClasses, Undeclared> {
        self.tool_classes.as_ref().ok_or_else(|| Undeclared {
            adapter: adapter.to_string(),
            fields: vec![Field::ToolClasses],
        })
    }
}

/// Why a declaration supplied as data was not registered.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unregistered {
    /// A field was left unset. Nothing defaults (section 3.1).
    #[error(
        "the capability declaration leaves `{field}` unset; an adapter sets every field and \
         nothing defaults (spec 047 section 3.1)"
    )]
    Unset {
        /// The field, as spec 047 writes it.
        field: &'static str,
    },
    /// A field is set to a value registration refuses (spec 089 section
    /// 3.1).
    #[error("the capability declaration's `{field}` is refused: {detail}")]
    Refused {
        /// The field, as its spec writes it.
        field: &'static str,
        /// What was refused.
        detail: String,
    },
    /// The declaration is not an object of the declared fields.
    #[error("the capability declaration is not readable: {detail}")]
    Unreadable {
        /// Why.
        detail: String,
    },
}

/// Register a declaration supplied as data.
///
/// Every field must be present, `versionField`, `toolClasses` and
/// `hookFailure` included:
/// an explicit `null` declares none, and an absent key is refused rather than
/// read as that. A key that is not a field is refused, because a misspelt
/// field is an unset one. `toolClasses`, when not `null`, is an object of
/// exactly `reading`, `writing` and `executing`, each a list of tool names;
/// an empty name and a name in two classes, or twice in one, are refused
/// (spec 089 section 3.1).
///
/// # Errors
///
/// [`Unregistered::Unset`] naming the first field left unset, in the order
/// section 3.1 lists them, [`Unregistered::Refused`] naming what was refused
/// in a field, or [`Unregistered::Unreadable`].
pub fn register(declared: &serde_json::Value) -> Result<AdapterCapabilities, Unregistered> {
    let Some(object) = declared.as_object() else {
        return Err(Unregistered::Unreadable {
            detail: "not an object".into(),
        });
    };
    if let Some(field) = Field::ALL
        .into_iter()
        .find(|f| !object.contains_key(f.key()))
    {
        return Err(Unregistered::Unset {
            field: field.name(),
        });
    }
    let refused = |detail: String| Unregistered::Refused {
        field: Field::ToolClasses.name(),
        detail,
    };
    if let Some(classes) = object
        .get(Field::ToolClasses.key())
        .and_then(serde_json::Value::as_object)
    {
        const MEMBERS: [&str; 3] = ["reading", "writing", "executing"];
        if let Some(missing) = MEMBERS.iter().find(|m| !classes.contains_key(**m)) {
            return Err(refused(format!("the member `{missing}` is missing")));
        }
        if let Some(unknown) = classes.keys().find(|k| !MEMBERS.contains(&k.as_str())) {
            return Err(refused(format!("the member `{unknown}` is not a class")));
        }
    }
    let registered: AdapterCapabilities =
        serde_json::from_value(declared.clone()).map_err(|e| Unregistered::Unreadable {
            detail: e.to_string(),
        })?;
    if let Some(detail) = registered
        .tool_classes
        .as_ref()
        .and_then(ToolClasses::refusal)
    {
        return Err(refused(detail));
    }
    Ok(registered)
}

/// What a run needs of a declaration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Needs {
    /// Declared `false`: refused before spawn, naming the field.
    #[serde(default)]
    pub required: Vec<Field>,
    /// Declared `false`: runs, degraded, and recorded.
    #[serde(default)]
    pub preferred: Vec<Field>,
}

impl Needs {
    /// Nothing asked for.
    pub fn none() -> Self {
        Self::default()
    }

    /// Require a field.
    #[must_use]
    pub fn requiring(mut self, field: Field) -> Self {
        self.required.push(field);
        self
    }

    /// Prefer a field.
    #[must_use]
    pub fn preferring(mut self, field: Field) -> Self {
        self.preferred.push(field);
        self
    }

    /// What a witness requirement adds (spec 013, `run --witness` and `run
    /// --require-witness`): the stream must be capturable and the provider
    /// routable through the reserved endpoint. Required under a requirement,
    /// preferred under a request alone, and nothing otherwise.
    #[must_use]
    pub fn witnessing(self, witness: Requirement) -> Self {
        let fields = [Field::StreamWitness, Field::WireSidecar];
        if witness.required {
            fields.into_iter().fold(self, Self::requiring)
        } else if witness.requested {
            fields.into_iter().fold(self, Self::preferring)
        } else {
            self
        }
    }

    /// What a supervised provider launch needs (`run`), the one definition
    /// the launch and the seam's own test both read.
    ///
    /// Every launch hands the provider a per-run configuration directory
    /// (spec 042 section 3.1) and the floor through a settings document
    /// (spec 002 section 3.27), so both are required. A managed launch also
    /// registers its startup hook and admission gate in that document (spec
    /// 002 section 3.32 rule 25), so it requires print-mode hooks. The
    /// witness adds [`Needs::witnessing`].
    #[must_use]
    pub fn launch(witness: Requirement, managed: bool) -> Self {
        let needs = Self::none()
            .requiring(Field::PerRunConfigDir)
            .requiring(Field::SettingsFileTransport);
        let needs = if managed {
            needs.requiring(Field::PrintModeHooks)
        } else {
            needs
        };
        needs.witnessing(witness)
    }
}

/// How a run's needs and a declaration line up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fit {
    /// Required fields the declaration does not declare. Non-empty refuses.
    pub missing_required: Vec<Field>,
    /// Preferred fields the declaration does not declare. Runs degraded.
    pub degraded: Vec<Field>,
}

/// A refusal for an undeclared capability field (section 3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undeclared {
    /// The adapter, for the record. Named, never compared.
    pub adapter: String,
    /// The required fields it does not declare.
    pub fields: Vec<Field>,
}

impl std::fmt::Display for Undeclared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fields: Vec<&str> = self.fields.iter().map(|field| field.name()).collect();
        write!(
            f,
            "{REASON}: adapter {} does not declare {}; refused before spawn (spec 047 section 3.3)",
            self.adapter,
            fields.join(", ")
        )
    }
}

impl std::error::Error for Undeclared {}

impl Fit {
    /// Whether this must refuse before any process is spawned.
    pub fn refuses(&self) -> bool {
        !self.missing_required.is_empty()
    }

    /// The refusal, when one is due.
    pub fn refusal(&self, adapter: &str) -> Option<Undeclared> {
        self.refuses().then(|| Undeclared {
            adapter: adapter.to_string(),
            fields: self.missing_required.clone(),
        })
    }

    /// The witness requirement a launch proceeds under. A witness that was
    /// only requested, against an adapter that does not declare what
    /// capture needs, is not started: the run proceeds unwitnessed and the
    /// degradation is recorded. A required one is never weakened here; it
    /// is refused by [`Fit::refusal`].
    #[must_use]
    pub fn witness_requirement(&self, witness: Requirement) -> Requirement {
        let degraded = [Field::StreamWitness, Field::WireSidecar]
            .iter()
            .any(|f| self.degraded.contains(f));
        if degraded && !witness.required {
            Requirement::DEFAULT
        } else {
            witness
        }
    }
}

/// Line a run's needs up against a declaration.
pub fn fit(declared: &AdapterCapabilities, needs: &Needs) -> Fit {
    let absent = |fields: &[Field]| -> Vec<Field> {
        fields
            .iter()
            .filter(|f| !declared.declares(**f))
            .copied()
            .collect()
    };
    Fit {
        missing_required: absent(&needs.required),
        degraded: absent(&needs.preferred),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_true() -> serde_json::Value {
        serde_json::json!({
            "streamWitness": true,
            "printModeHooks": true,
            "wireSidecar": true,
            "perRunConfigDir": true,
            "settingsFileTransport": true,
            "versionField": "version",
            "toolClasses": {"reading": ["r"], "writing": ["w"], "executing": ["x"]},
            "hookFailure": {
                "providerVersion": "1.0.0",
                "capture": "captures/hook-failure/1.0.0",
                "nonBlockingExit": "proceeds",
                "timeout": "proceeds",
                "notStarted": "blocks",
            },
        })
    }

    #[test]
    fn every_field_has_a_distinct_name_and_key() {
        let mut names: Vec<_> = Field::ALL.iter().map(|f| f.name()).collect();
        let mut keys: Vec<_> = Field::ALL.iter().map(|f| f.key()).collect();
        names.sort_unstable();
        names.dedup();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(names.len(), 8);
        assert_eq!(keys.len(), 8);
    }

    #[test]
    fn a_complete_declaration_registers() {
        let declared = register(&all_true()).expect("registers");
        assert!(Field::ALL.iter().all(|f| declared.declares(*f)));
    }

    #[test]
    fn each_unset_field_is_refused_by_name() {
        for field in Field::ALL {
            let mut value = all_true();
            value.as_object_mut().unwrap().remove(field.key());
            assert_eq!(
                register(&value),
                Err(Unregistered::Unset {
                    field: field.name()
                })
            );
        }
    }

    #[test]
    fn an_explicit_null_version_field_is_set_to_none() {
        let mut value = all_true();
        value["versionField"] = serde_json::Value::Null;
        let declared = register(&value).expect("registers");
        assert!(!declared.declares(Field::VersionField));
    }

    #[test]
    fn tool_classes_name_an_unnamed_tool_executing() {
        let declared = register(&all_true()).unwrap();
        let classes = declared.tool_classes.as_ref().unwrap();
        assert_eq!(classes.class_of("r"), ToolClass::Reading);
        assert_eq!(classes.class_of("w"), ToolClass::Writing);
        assert_eq!(classes.class_of("x"), ToolClass::Executing);
        assert_eq!(classes.class_of("unnamed"), ToolClass::Executing);
    }

    #[test]
    fn hook_failure_is_required_for_the_measured_version_only() {
        let declared = register(&all_true()).unwrap();
        let measured = declared.require_hook_failure("fixture", None).unwrap();
        assert_eq!(measured.timeout, HookFailureAnswer::Proceeds);
        assert_eq!(measured.not_started, HookFailureAnswer::Blocks);
        assert!(
            declared
                .require_hook_failure("fixture", Some("1.0.0 (Provider)"))
                .is_ok()
        );
        let other = declared
            .require_hook_failure("fixture", Some("1.0.1"))
            .unwrap_err();
        assert!(other.to_string().starts_with(HOOK_FAILURE_UNMEASURED));
        assert!(other.to_string().contains("1.0.0") && other.to_string().contains("1.0.1"));

        let mut value = all_true();
        value["hookFailure"] = serde_json::Value::Null;
        let none = register(&value).unwrap();
        let refused = none.require_hook_failure("fixture", None).unwrap_err();
        assert!(refused.to_string().contains("declares no `hook_failure`"));
    }

    #[test]
    fn a_misspelt_field_is_refused() {
        let mut value = all_true();
        value["streamWitnes"] = true.into();
        assert!(matches!(
            register(&value),
            Err(Unregistered::Unreadable { .. })
        ));
    }

    #[test]
    fn a_preferred_witness_degrades_and_a_required_one_does_not() {
        let mut value = all_true();
        value["streamWitness"] = false.into();
        let declared = register(&value).unwrap();
        let requested = Requirement {
            requested: true,
            required: false,
        };
        let f = fit(&declared, &Needs::none().witnessing(requested));
        assert!(!f.refuses());
        assert_eq!(f.degraded, [Field::StreamWitness]);
        assert_eq!(f.witness_requirement(requested), Requirement::DEFAULT);

        let required = Requirement {
            requested: true,
            required: true,
        };
        let f = fit(&declared, &Needs::none().witnessing(required));
        assert_eq!(f.witness_requirement(required), required);
        let refusal = f.refusal("fixture").expect("refuses");
        assert_eq!(refusal.fields, [Field::StreamWitness]);
        assert!(refusal.to_string().starts_with(REASON));
        assert!(refusal.to_string().contains("stream_witness"));
    }
}
