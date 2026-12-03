//! What every attempt reports about how it actually ran.
//!
//! Spec 004 section 3.7. The attempt record and the outcome both carry the
//! adapter name and version, its qualification state, the capabilities
//! requested, applied and degraded, and whether the constructed environment was
//! applied, degraded or refused, **with each residual named**.
//!
//! An operator never has to ask what posture a run actually had.

use crate::capability::Capability;
use crate::coverage::{Coverage, CoverageRecord};
use crate::environment::{ChildEnvironment, EnvironmentState, RESIDUALS, UNCONFINED_HOME};
use crate::manifest::{Manifest, Qualification};
use serde::{Deserialize, Serialize};

/// The permission mode an attempt was granted, beside the one observed.
///
/// Spec 078 section 3.3: the grant is observed, not assumed. `granted` is what
/// the settings document the adapter delivered carries; `reported` is what
/// the provider's init event names as in force. Neither is inferred from the
/// other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionMode {
    /// The mode the delivered settings document grants. `None` for a document
    /// that grants none.
    pub granted: Option<String>,
    /// The mode the init event reported. `None` when no init event was read
    /// or the event named no mode.
    pub reported: Option<String>,
}

impl PermissionMode {
    /// Why a session that reported itself did not run under its grant, or
    /// `None` when nothing was granted or the reported mode is the granted
    /// one.
    pub fn mismatch(&self) -> Option<String> {
        let granted = self.granted.as_deref()?;
        match self.reported.as_deref() {
            Some(reported) if reported == granted => None,
            Some(reported) => Some(format!(
                "the settings document granted the permission mode `{granted}` and the \
                 provider's init event reported `{reported}`: the session did not run under \
                 the mode it was granted"
            )),
            None => Some(format!(
                "the settings document granted the permission mode `{granted}` and the \
                 provider's init event reported none: the session is not known to have run \
                 under the mode it was granted"
            )),
        }
    }

    /// One line for a reader, naming an absent mode as `none`.
    pub fn render(&self) -> String {
        format!(
            "permission mode granted {} reported {}\n",
            self.granted.as_deref().unwrap_or("none"),
            self.reported.as_deref().unwrap_or("none")
        )
    }
}

/// The posture of one attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posture {
    /// The adapter's name.
    pub adapter: String,
    /// Its binary version.
    pub adapter_version: String,
    /// Qualified, or running and labelled unqualified.
    pub qualification: Qualification,
    /// What the run asked to require.
    pub required: Vec<Capability>,
    /// What it asked to prefer.
    pub preferred: Vec<Capability>,
    /// What the provider's init event said it actually applied.
    ///
    /// Recorded **as observed**, never as declared.
    pub applied: Vec<Capability>,
    /// What the negotiation degraded.
    pub degraded: Vec<Capability>,
    /// Applied, degraded or refused.
    pub environment: EnvironmentState,
    /// Every residual of the constructed environment, named.
    pub residuals: Vec<String>,
    /// True when the attempt's refusal account cannot be verified.
    pub unverifiable_refusal_account: bool,
    /// Set when a child left a process behind after the kill.
    ///
    /// Section 3.8: reported as a residual on the attempt, **never reported as
    /// a clean termination**.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surviving_processes: Option<String>,
    /// The command coverage (section 3.17 rule 5): the allowance compared with
    /// the programs the attempt's suite names. An attempt recorded before that
    /// section has none and reads as `not-checked`, never as covered.
    #[serde(default)]
    pub coverage: CoverageRecord,
    /// Exact admitted OS boundary; absence on older records means unconfined.
    #[serde(default)]
    pub confinement: Option<crate::boundary::Record>,
    /// The permission mode granted and the mode the provider reported (spec
    /// 078 section 3.3). Absent from a record written before that section and
    /// from an adapter that states none. Named by spec 006's convention: this
    /// record's older keys predate it and this one does not.
    #[serde(
        default,
        rename = "permissionMode",
        skip_serializing_if = "Option::is_none"
    )]
    pub permission_mode: Option<PermissionMode>,
}

impl Posture {
    /// Attach the measured boundary without retaining an unconfined-home claim.
    #[must_use]
    pub fn with_confinement(mut self, record: crate::boundary::Record) -> Self {
        self.residuals
            .retain(|residual| residual != UNCONFINED_HOME);
        self.confinement = Some(record);
        self
    }
    /// State the permission mode the attempt was granted and the one the
    /// provider's init event reported (spec 078 section 3.3).
    #[must_use]
    pub fn with_permission_mode(mut self, mode: PermissionMode) -> Self {
        self.permission_mode = Some(mode);
        self
    }

    /// Record the supervisor's observed applied set and process residuals.
    /// Missing initialization records no applied capabilities, never the
    /// manifest's declarations as observations.
    #[must_use]
    pub fn with_execution(mut self, supervised: &crate::supervisor::Supervised) -> Self {
        self.applied = supervised
            .events
            .iter()
            .find_map(|event| match event {
                crate::protocol::Event::Init { applied, .. } => Some(applied.clone()),
                _ => None,
            })
            .unwrap_or_default();
        self.surviving_processes = supervised.surviving_processes.clone();
        self
    }

    /// Build a posture from the parts an attempt already has.
    pub fn new(
        manifest: &Manifest,
        qualification: Qualification,
        requested: &crate::capability::Requested,
        negotiation: &crate::capability::Negotiation,
        applied: &[Capability],
        environment: &ChildEnvironment,
    ) -> Self {
        let posture = Self {
            adapter: manifest.adapter.clone(),
            adapter_version: manifest.version.clone(),
            qualification,
            required: requested.required.clone(),
            preferred: requested.preferred.clone(),
            applied: applied.to_vec(),
            degraded: negotiation.degraded.clone(),
            environment: environment.state.clone(),
            residuals: RESIDUALS.iter().map(|s| (*s).to_string()).collect(),
            unverifiable_refusal_account: negotiation.unverifiable_refusal_account(),
            surviving_processes: None,
            coverage: CoverageRecord::default(),
            // Set below, with the residual it removes.
            confinement: None,
            permission_mode: None,
        };
        match &environment.confinement {
            Some(boundary) => posture.with_confinement(boundary.record().clone()),
            None => posture,
        }
    }

    /// Record the command coverage this attempt was compared under.
    #[must_use]
    pub fn with_coverage(mut self, coverage: Coverage) -> Self {
        self.coverage = CoverageRecord::Checked(Box::new(coverage));
        self
    }

    /// Note that a process outlived the kill.
    #[must_use]
    pub fn with_surviving_processes(mut self, detail: &str) -> Self {
        self.surviving_processes = Some(detail.to_string());
        self
    }

    /// Whether this attempt may be described as cleanly terminated.
    ///
    /// A survivor makes the answer no, whatever else went right.
    pub fn clean_termination(&self) -> bool {
        self.surviving_processes.is_none()
    }

    /// A rendering an operator can read without asking a follow-up question.
    pub fn render(&self) -> String {
        let mut out = format!(
            "adapter {} {} ({})\n",
            self.adapter,
            self.adapter_version,
            self.qualification.word()
        );
        out.push_str(&format!(
            "capabilities required [{}] preferred [{}] applied [{}] degraded [{}]\n",
            tokens(&self.required),
            tokens(&self.preferred),
            tokens(&self.applied),
            tokens(&self.degraded)
        ));
        out.push_str(&match &self.environment {
            EnvironmentState::Applied => "environment applied\n".to_string(),
            EnvironmentState::Degraded { reasons } => {
                format!("environment degraded: {}\n", reasons.join("; "))
            }
            EnvironmentState::Refused { reasons } => {
                format!("environment refused: {}\n", reasons.join("; "))
            }
        });
        if self.unverifiable_refusal_account {
            out.push_str("refusal account: UNVERIFIABLE (structured-refusals degraded)\n");
        }
        if let Some(s) = &self.surviving_processes {
            out.push_str(&format!("residual: a process outlived the kill: {s}\n"));
        }
        match &self.confinement {
            Some(record) => {
                out.push_str(&format!(
                    "confinement {} {}\n",
                    record.mechanism, record.digest
                ));
                for item in &record.open_items {
                    out.push_str(&format!("open item: {item}\n"));
                }
            }
            None => out.push_str("confinement: unconfined (not recorded)\n"),
        }
        if let Some(mode) = &self.permission_mode {
            out.push_str(&mode.render());
        }
        out.push_str(&self.coverage.render());
        for r in &self.residuals {
            out.push_str(&format!("residual: {r}\n"));
        }
        out
    }
}

fn tokens(cs: &[Capability]) -> String {
    cs.iter().map(|c| c.token()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Requested, negotiate};
    use crate::environment::{Blueprint, CheckSuiteCommands, construct};

    /// Spec 078 section 3.3: the posture states the mode granted and the mode
    /// reported, in its record and in its rendering, and a posture that
    /// states none serializes as it did before.
    #[test]
    fn a_posture_states_the_mode_granted_and_the_mode_reported() {
        let (m, env) = parts();
        let requested = Requested::none();
        let n = negotiate(&requested, &m.supports);
        let bare = Posture::new(&m, Qualification::Unqualified, &requested, &n, &[], &env);
        assert!(bare.permission_mode.is_none());
        assert!(!bare.render().contains("permission mode"));
        let value = serde_json::to_value(&bare).unwrap();
        assert!(value.get("permissionMode").is_none());
        assert_eq!(serde_json::from_value::<Posture>(value).unwrap(), bare);

        let mode = PermissionMode {
            granted: Some("bypassPermissions".into()),
            reported: Some("default".into()),
        };
        assert!(mode.mismatch().is_some());
        let stated = bare.clone().with_permission_mode(mode.clone());
        assert!(
            stated
                .render()
                .contains("permission mode granted bypassPermissions reported default\n")
        );
        let value = serde_json::to_value(&stated).unwrap();
        assert_eq!(
            value["permissionMode"],
            serde_json::json!({"granted": "bypassPermissions", "reported": "default"})
        );
        assert_eq!(serde_json::from_value::<Posture>(value).unwrap(), stated);

        let absent = PermissionMode {
            granted: Some("bypassPermissions".into()),
            reported: None,
        };
        assert!(absent.mismatch().is_some());
        assert!(absent.render().contains("reported none"));
        let same = PermissionMode {
            granted: Some("bypassPermissions".into()),
            reported: Some("bypassPermissions".into()),
        };
        assert_eq!(same.mismatch(), None);
        assert_eq!(PermissionMode::default().mismatch(), None);
    }

    fn parts() -> (Manifest, ChildEnvironment) {
        (
            Manifest {
                adapter: "fixture".into(),
                version: "1.0.0".into(),
                supports: vec![Capability::TurnLimit],
                requires_commands: vec![],
            },
            construct(&Blueprint::empty(), &CheckSuiteCommands::default()),
        )
    }

    #[test]
    fn a_posture_names_every_residual_even_when_everything_applied() {
        let (m, env) = parts();
        let requested = Requested::none().requiring(Capability::TurnLimit);
        let n = negotiate(&requested, &m.supports);
        let p = Posture::new(
            &m,
            Qualification::Qualified,
            &requested,
            &n,
            &[Capability::TurnLimit],
            &env,
        );
        assert_eq!(p.residuals.len(), RESIDUALS.len());
        assert!(p.render().contains("residual:"));
    }

    #[test]
    fn an_unqualified_adapter_is_labelled_in_the_posture() {
        let (m, env) = parts();
        let requested = Requested::none();
        let n = negotiate(&requested, &m.supports);
        let p = Posture::new(&m, Qualification::Unqualified, &requested, &n, &[], &env);
        assert!(p.render().contains("unqualified"));
    }

    #[test]
    fn a_degraded_structured_refusals_token_labels_the_account_unverifiable() {
        let (m, env) = parts();
        let requested = Requested::none().preferring(Capability::StructuredRefusals);
        let n = negotiate(&requested, &m.supports);
        let p = Posture::new(&m, Qualification::Qualified, &requested, &n, &[], &env);
        assert!(p.unverifiable_refusal_account);
        assert!(p.render().contains("UNVERIFIABLE"));
    }

    #[test]
    fn a_surviving_process_is_a_residual_and_not_a_clean_termination() {
        let (m, env) = parts();
        let requested = Requested::none();
        let n = negotiate(&requested, &m.supports);
        let p = Posture::new(&m, Qualification::Qualified, &requested, &n, &[], &env)
            .with_surviving_processes("pid 4242 in the process group");
        assert!(!p.clean_termination());
        assert!(p.render().contains("outlived the kill"));
    }

    #[test]
    fn a_posture_recorded_before_section_3_17_reads_as_not_checked() {
        let (m, env) = parts();
        let requested = Requested::none();
        let n = negotiate(&requested, &m.supports);
        let p = Posture::new(&m, Qualification::Qualified, &requested, &n, &[], &env);
        let mut old = serde_json::to_value(&p).unwrap();
        old.as_object_mut().unwrap().remove("coverage");
        let read: Posture = serde_json::from_value(old).unwrap();
        assert_eq!(read.coverage, CoverageRecord::default());
        assert!(read.render().contains("command coverage: not checked"));
        assert_eq!(
            serde_json::to_value(&read).unwrap()["coverage"],
            "not-checked"
        );
    }

    #[test]
    fn the_applied_set_is_what_was_observed_not_what_was_declared() {
        let (m, env) = parts();
        let requested = Requested::none().requiring(Capability::TurnLimit);
        let n = negotiate(&requested, &m.supports);
        // Declared turn-limit; the init event applied nothing.
        let p = Posture::new(&m, Qualification::Qualified, &requested, &n, &[], &env);
        assert!(p.applied.is_empty());
        assert_eq!(p.required, [Capability::TurnLimit]);
    }
}
