//! The diagnostic surface. Read-only, always.
//!
//! Spec 002 section 3.5. `doctor` reports exactly one state per manifest entry,
//! plus pin mismatches, adapters configured versus available, and absent
//! prerequisites. **It never repairs.** A diagnostic that fixes what it measures
//! cannot be trusted to measure it.

use crate::adapter::{Declaration, HarnessProbe, Readiness, readiness};
use crate::claimant::{Claimant, ForeignClaims, ShadowResolver, resolve};
use crate::digest::{digest_bytes, digest_file};
use crate::manifest::{Class, Manifest, Role, UNPINNED};
use std::path::Path;

/// The state of one manifest entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// On disk, digest matches, and it is the copy a session would resolve.
    Present,
    /// On disk, digest differs. Left alone.
    Drifted {
        /// What the manifest records.
        expected: String,
        /// What is on disk.
        found: String,
    },
    /// In the manifest, absent on disk.
    Missing,
    /// On disk and claimed by another installer. Refused for management.
    Foreign {
        /// Who claims it.
        claimant: Claimant,
    },
    /// Digest matches, but this is not the copy a session would resolve.
    ///
    /// The distinction that makes this state necessary: a digest match is not
    /// evidence that the file is in force.
    Shadowed {
        /// The claimant that wins resolution.
        claimant: Claimant,
    },
    /// An authored input whose bytes are still its seed (spec 002 section 5,
    /// 2026-09-24, provenance item 2). Information, not a finding.
    Seeded,
    /// An authored input the project has edited. Information, not a finding:
    /// editing it is expected, and the digest comparison is not the control
    /// for authored text.
    Customized {
        /// The seed digest the manifest records.
        seed: String,
        /// What is on disk.
        found: String,
    },
    /// An adopted authored input the project has edited (spec 112 R-1).
    /// Information, not a finding: the product never owned the file, and the
    /// digest it recorded was an observation at adoption, not a control.
    /// Its word is `customized`, as for an edited managed authored input.
    AdoptedCustomized {
        /// The digest the manifest recorded when the file was adopted.
        adopted: String,
        /// What is on disk.
        found: String,
    },
}

impl State {
    /// Whether this state should make `doctor` exit non-zero.
    ///
    /// `shadowed` counts: a file that is present, correct, and not what runs is
    /// exactly as broken as one that is missing, and harder to notice.
    pub fn is_finding(&self) -> bool {
        !matches!(
            self,
            State::Present
                | State::Seeded
                | State::Customized { .. }
                | State::AdoptedCustomized { .. }
        )
    }

    /// A one-word rendering, the vocabulary of section 3.5's table.
    pub fn word(&self) -> &'static str {
        match self {
            State::Present => "present",
            State::Drifted { .. } => "drifted",
            State::Missing => "missing",
            State::Foreign { .. } => "foreign",
            State::Shadowed { .. } => "shadowed",
            State::Seeded => "seeded",
            State::Customized { .. } | State::AdoptedCustomized { .. } => "customized",
        }
    }
}

/// One entry's diagnosis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryReport {
    /// Repository-relative path.
    pub path: String,
    /// Managed or adopted.
    pub class: Class,
    /// Its state.
    pub state: State,
}

/// A finding that is not about one manifest entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// A recorded pin does not match what is present now.
    PinMismatch {
        /// Which pin.
        pin: String,
        /// What the manifest records.
        recorded: String,
        /// What is present.
        found: String,
    },
    /// A configured adapter is not available: its harness or a prerequisite is
    /// absent.
    AdapterUnavailable {
        /// The adapter's name.
        adapter: String,
        /// What is missing.
        missing: Vec<String>,
    },
    /// A path this product's own adapters write, present on disk, absent from
    /// the manifest.
    ///
    /// Section 3.2 calls this a defect, and it is: the three classes are
    /// disjoint and exhaustive by construction, so a path the product wrote and
    /// did not record is the one thing the model does not admit.
    UnmanagedWrite {
        /// The path.
        path: String,
        /// The adapter whose declaration covers it.
        adapter: String,
    },
    /// A path one of this product's adapters would write, held by a file this
    /// product did not write and no manifest records.
    ///
    /// Sections 3.8 and 3.10: such a path is classed `foreign`, and section
    /// 3.21 part 1 makes the finding name an owner, not only a path. Its bytes
    /// are not the ones the adapter declares, so this product did not put them
    /// there (see section 5, 2026-09-23), and section 3.2 makes the file the
    /// user's.
    Foreign {
        /// The path.
        path: String,
        /// The adapter whose declaration covers it.
        adapter: String,
        /// Who holds it.
        claimant: Claimant,
    },
    /// A tracked modification is no longer in the file it was made to.
    ///
    /// Spec 002 section 3.13: the modification is one line inside a file this
    /// product does not own, so its absence is a finding and never a repair.
    /// The user removed the line, which is their right; the record says so.
    ModificationLost {
        /// The file.
        path: String,
        /// The line that is gone.
        line: String,
    },
    /// A committed declared value names one machine rather than a requirement.
    ///
    /// Spec 002 section 3.12. Refused at write time, and reported here for a
    /// declaration that arrived some other way, such as a hand edit.
    NonPortableDeclaration {
        /// Which map: `requirements` or `overrides`.
        field: String,
        /// The key.
        key: String,
        /// Why it is not portable.
        reason: String,
    },
    /// The committed harness requirement and the home disagree.
    ///
    /// Spec 002 section 3.25 names `doctor` as one of the four things that stay
    /// possible while managed execution is refused, and this is that: the
    /// disagreement, reported. The comparison is made by the crate that owns
    /// the harness, because this crate cannot see a home; the caller supplies
    /// the answer and `doctor` reports it beside everything else, so an
    /// operator diagnosing a refusal reads one report rather than two.
    ///
    /// Reporting only. Nothing here installs, selects or commits a
    /// requirement, which is the same rule as every other finding.
    HarnessRequirement {
        /// The standing's one-word name.
        standing: String,
        /// Why managed execution is refused.
        reason: String,
    },
    /// Two of a path's three ownership facts disagree (spec 026).
    OwnershipDisagreement(crate::ownership::Disagreement),
}

impl Finding {
    /// A one-line rendering for a report.
    pub fn describe(&self) -> String {
        match self {
            Finding::PinMismatch {
                pin,
                recorded,
                found,
            } if pin == "spec-spine" => {
                format!("pin spec-spine: declared {recorded}, observed executable {found}")
            }
            Finding::PinMismatch {
                pin,
                recorded,
                found,
            } => format!("pin {pin}: recorded {recorded}, found {found}"),
            Finding::AdapterUnavailable { adapter, missing } => {
                format!(
                    "adapter {adapter} unavailable, missing {}",
                    missing.join(", ")
                )
            }
            Finding::UnmanagedWrite { path, adapter } => {
                format!("unmanaged-write {path}, declared by adapter {adapter}")
            }
            Finding::Foreign {
                path,
                adapter,
                claimant,
            } => format!(
                "foreign {path}, owner {}, declared by adapter {adapter}; never written over",
                claimant.owner()
            ),
            Finding::ModificationLost { path, line } => {
                format!("modification-lost {path}: `{line}` is no longer in the file")
            }
            Finding::NonPortableDeclaration { field, key, reason } => {
                format!("non-portable-declaration {field}.{key}: {reason}")
            }
            Finding::HarnessRequirement { standing, reason } => {
                format!("harness-requirement {standing}: {reason}")
            }
            Finding::OwnershipDisagreement(d) => d.describe(),
        }
    }
}

/// Everything `doctor` found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// One line per manifest entry.
    pub entries: Vec<EntryReport>,
    /// Everything else.
    pub findings: Vec<Finding>,
    /// Information that is not a finding: it never changes the exit code.
    pub notes: Vec<String>,
    /// The host facts a run depends on (spec 094 section 3.5), when the
    /// caller checked them. This crate cannot see an adapter, a product home
    /// or a boundary, so the caller supplies each fact and the report carries
    /// and judges them beside everything else.
    pub run_path: Option<RunPath>,
}

/// The run-path section of `doctor` (spec 094 section 3.5): one entry per
/// fact, in the order the section's table names them.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPath {
    /// The facts, each named.
    pub facts: Vec<RunPathFact>,
}

/// The seven facts of spec 094 section 3.5, by the names its table gives.
pub const RUN_PATH_FACTS: [&str; 7] = [
    "adapterExecutable",
    "adapterVersion",
    "qualification",
    "providerToken",
    "productHome",
    "loopbackBind",
    "boundarySelfTest",
];

/// One run-path fact and what its check found.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPathFact {
    /// One of [`RUN_PATH_FACTS`].
    pub fact: String,
    /// What the check found.
    pub state: FactState,
    /// What is present (a path, a version), or the reason the check gave,
    /// or why it could not be checked.
    pub detail: String,
}

/// What one run-path check found. Only `present` is not a finding; `unknown`
/// is never reported as present.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FactState {
    /// The fact holds.
    Present,
    /// The fact does not hold.
    Absent,
    /// The check refused, with the reason it gave.
    Refused,
    /// The check could not be made.
    Unknown,
}

impl FactState {
    /// The word this state is reported as.
    pub fn word(self) -> &'static str {
        match self {
            FactState::Present => "present",
            FactState::Absent => "absent",
            FactState::Refused => "refused",
            FactState::Unknown => "unknown",
        }
    }
}

impl RunPath {
    /// Whether any fact is a finding: anything other than `present`.
    pub fn has_findings(&self) -> bool {
        self.facts.iter().any(|f| f.state != FactState::Present)
    }
}

impl Report {
    /// True when anything is wrong.
    pub fn has_findings(&self) -> bool {
        !self.findings.is_empty()
            || self.entries.iter().any(|e| e.state.is_finding())
            || self.run_path.as_ref().is_some_and(RunPath::has_findings)
    }

    /// The process exit code this report implies.
    ///
    /// Section 3.10: non-zero on any `drifted`, `missing`, `foreign` or
    /// `unmanaged-write`. `shadowed` joins them for the reason given on
    /// [`State::is_finding`].
    pub fn exit_code(&self) -> i32 {
        i32::from(self.has_findings())
    }

    /// A human-readable rendering.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&format!("{:<9} {}", e.state.word(), e.path));
            match &e.state {
                State::Drifted { expected, found } => {
                    out.push_str(&format!(" (expected {expected}, found {found})"));
                }
                State::Customized { seed, found } => {
                    out.push_str(&format!(" (seed {seed}, found {found})"));
                }
                State::AdoptedCustomized { adopted, found } => {
                    out.push_str(&format!(" (adopted {adopted}, found {found})"));
                }
                State::Foreign { claimant } | State::Shadowed { claimant } => {
                    out.push_str(&format!(" ({})", claimant.describe()));
                }
                _ => {}
            }
            out.push('\n');
        }
        for f in &self.findings {
            out.push_str(&format!("finding   {}\n", f.describe()));
        }
        for f in self.run_path.iter().flat_map(|r| &r.facts) {
            let label = if f.state == FactState::Present {
                "run-path "
            } else {
                "finding   run-path"
            };
            out.push_str(&format!(
                "{label} {} {}: {}\n",
                f.fact,
                f.state.word(),
                f.detail
            ));
        }
        for n in &self.notes {
            out.push_str(&format!("info      {n}\n"));
        }
        out
    }
}

/// What is true of the environment right now, for the pins to be compared
/// against. Supplied by the caller: this crate does not shell out to discover
/// its own version.
#[derive(Debug, Clone, Default)]
pub struct Observed {
    /// This product's running version.
    pub product: Option<String>,
    /// The version the `spec-spine` executable found now answers: an
    /// observation, compared against the declared pin and never recorded as
    /// one.
    pub spec_spine: Option<String>,
}

/// Diagnose a target. Reads only; repairs nothing.
///
/// `authored_inputs` answers whether a repository-relative path is on the
/// closed authored-input list (spec 002 section 5, 2026-09-24, item 1). The
/// list is spelled by the layout the governance producer is called with,
/// which this crate does not own, so the caller supplies it; a caller that
/// answers `false` for every path gets the behavior before spec 112.
#[allow(clippy::too_many_arguments)]
pub fn doctor(
    root: &Path,
    manifest: &Manifest,
    declarations: &[Declaration],
    probe: &dyn HarnessProbe,
    foreign: &ForeignClaims,
    shadows: &dyn ShadowResolver,
    observed: &Observed,
    authored_inputs: &dyn Fn(&str) -> bool,
) -> std::io::Result<Report> {
    let mut report = Report::default();

    for entry in &manifest.entries {
        let on_disk = digest_file(&resolve(root, &entry.path))?;
        let authored = entry.class == Class::Managed && entry.role == Role::AuthoredInput;
        // Spec 112 R-1: only an adopted entry on the closed list. Every other
        // adopted entry, and every managed reference, still drifts.
        let adopted_authored = entry.class == Class::Adopted && authored_inputs(&entry.path);
        let state = match on_disk {
            None => State::Missing,
            Some((found, _)) if adopted_authored && found != entry.digest => {
                State::AdoptedCustomized {
                    adopted: entry.digest.clone(),
                    found,
                }
            }
            Some((found, _)) if authored && found != entry.digest => State::Customized {
                seed: entry.digest.clone(),
                found,
            },
            Some(_) if authored => State::Seeded,
            Some((found, _)) if found != entry.digest => State::Drifted {
                expected: entry.digest.clone(),
                found,
            },
            Some(_) => {
                // Digest matches. Two things can still be wrong with it.
                let transferred = entry.transfer.is_some();
                match foreign.claimant_of(&entry.path) {
                    Some(claimant) if !transferred => State::Foreign {
                        claimant: claimant.clone(),
                    },
                    _ => match shadows.shadowing_claimant(root, &entry.path) {
                        Some(claimant) => State::Shadowed { claimant },
                        None => State::Present,
                    },
                }
            }
        };
        report.entries.push(EntryReport {
            path: entry.path.clone(),
            class: entry.class,
            state,
        });
    }

    for d in declarations {
        if let Readiness::Refused { missing } = readiness(d, probe) {
            report.findings.push(Finding::AdapterUnavailable {
                adapter: d.name.clone(),
                missing,
            });
        }
        for file in &d.files {
            if manifest.records(&file.path) {
                continue;
            }
            let at = resolve(root, &file.path);
            if !at.exists() {
                continue;
            }
            // A directory where a file is declared holds no bytes this product
            // wrote; it digests to nothing and so matches nothing.
            let found = if at.is_file() {
                digest_file(&at)?.map(|(d, _)| d)
            } else {
                None
            };
            // Present, declared by one of our own adapters, not recorded. Who
            // holds it decides which finding it is.
            let finding = match foreign.claimant_of(&file.path) {
                // Another installer's file: named with that owner.
                Some(claimant) => Finding::Foreign {
                    path: file.path.clone(),
                    adapter: d.name.clone(),
                    claimant: claimant.clone(),
                },
                // Exactly the bytes the adapter declares: this product writes
                // nothing else, so this is a write it did not record.
                None if found.as_deref() == Some(digest_bytes(&file.contents).as_str()) => {
                    Finding::UnmanagedWrite {
                        path: file.path.clone(),
                        adapter: d.name.clone(),
                    }
                }
                // Any other bytes were not written by this product, so the
                // file is the user's (section 3.2), which is the `foreign`
                // case of sections 3.8 and 3.10.
                None => Finding::Foreign {
                    path: file.path.clone(),
                    adapter: d.name.clone(),
                    claimant: Claimant::User {
                        path: file.path.clone(),
                    },
                },
            };
            report.findings.push(finding);
        }
    }

    // Spec 002 section 3.13: a tracked line that is gone is reported, never
    // reinserted. Reading the file rather than its digest, because the user is
    // free to edit everything else in it and only the line is ours.
    for modification in &manifest.modifications {
        let text = match std::fs::read_to_string(resolve(root, &modification.path)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        if !text.lines().any(|l| l.trim_end() == modification.line) {
            report.findings.push(Finding::ModificationLost {
                path: modification.path.clone(),
                line: modification.line.clone(),
            });
        }
    }

    for violation in manifest.project.portability_violations() {
        report.findings.push(Finding::NonPortableDeclaration {
            field: violation.field,
            key: violation.key,
            reason: violation.reason,
        });
    }

    if let Some(found) = &observed.product
        && *found != manifest.pins.product
    {
        report.findings.push(Finding::PinMismatch {
            pin: "product".into(),
            recorded: manifest.pins.product.clone(),
            found: found.clone(),
        });
    }
    // Spec 002 section 5, 2026-09-24, provenance item 4. The declared pin is
    // compared twice, and each disagreement is its own line naming both
    // values: against the executable observed now, a finding; against the
    // producer identity recorded beside it, information, because a project
    // may move its own pin (the exact-pin entry of the same date, item 7).
    // `unpinned` has nothing to compare and is reported as information.
    let declared = &manifest.pins.spec_spine;
    if declared == UNPINNED {
        report.notes.push(
            "spec-spine unpinned: the project declares no exact required_version".to_string(),
        );
    } else {
        if let Some(producer) = &manifest.pins.producer
            && producer.version != *declared
        {
            report.notes.push(format!(
                "pin spec-spine: declared {declared}, producer identity {}@{}",
                producer.name, producer.version
            ));
        }
        if let Some(found) = &observed.spec_spine
            && found != declared
        {
            report.findings.push(Finding::PinMismatch {
                pin: "spec-spine".into(),
                recorded: declared.clone(),
                found: found.clone(),
            });
        }
    }
    if manifest.pins.producer.is_none() {
        report.notes.push(
            "producer recorded before provenance: no producer identity in the pins".to_string(),
        );
    }
    if report
        .entries
        .iter()
        .any(|e| matches!(e.state, State::Seeded | State::Customized { .. }))
    {
        report.notes.push(
            "authored inputs are compared with their seed for information only; \
             the control for authored text is spec-spine's check, the coupling gate and review"
                .to_string(),
        );
    }
    if report
        .entries
        .iter()
        .any(|e| matches!(e.state, State::AdoptedCustomized { .. }))
    {
        report.notes.push(
            "adopted authored inputs are compared with the digest observed at adoption for \
             information only; the product does not own them, and the control for authored text \
             is spec-spine's check, the coupling gate and review"
                .to_string(),
        );
    }
    for d in declarations {
        if let Some(recorded) = manifest.pins.adapters.get(&d.name)
            && *recorded != d.version
        {
            report.findings.push(Finding::PinMismatch {
                pin: format!("adapter {}", d.name),
                recorded: recorded.clone(),
                found: d.version.clone(),
            });
        }
    }

    report.entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(report)
}

#[cfg(test)]
mod run_path_tests {
    use super::*;

    fn fact(state: FactState) -> RunPathFact {
        RunPathFact {
            fact: "loopbackBind".into(),
            state,
            detail: "127.0.0.1:0".into(),
        }
    }

    /// Spec 094 section 3.5: any fact other than present is a finding and
    /// exits 1; unknown is never present.
    #[test]
    fn every_run_path_state_but_present_is_a_finding() {
        let mut report = Report::default();
        assert!(!report.has_findings());
        report.run_path = Some(RunPath {
            facts: vec![fact(FactState::Present)],
        });
        assert!(!report.has_findings());
        assert!(
            report
                .render()
                .starts_with("run-path  loopbackBind present")
        );
        for state in [FactState::Absent, FactState::Refused, FactState::Unknown] {
            report.run_path = Some(RunPath {
                facts: vec![fact(FactState::Present), fact(state)],
            });
            assert!(report.has_findings(), "{state:?}");
            assert_eq!(report.exit_code(), 1);
            assert!(
                report
                    .render()
                    .contains(&format!("finding   run-path loopbackBind {}", state.word()))
            );
        }
    }
}
