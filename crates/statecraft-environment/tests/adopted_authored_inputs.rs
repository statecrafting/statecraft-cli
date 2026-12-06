//! Spec 112: an adopted file on the closed authored-input list that the
//! project has edited is `customized`, information and not a finding. Every
//! other digest difference `doctor` reported as `drifted` still is one, and no
//! other verb changes what it does with an adopted entry.

use statecraft_environment::adapter::{Declaration, ManagedFile, StaticProbe};
use statecraft_environment::apply::remove;
use statecraft_environment::claimant::{ForeignClaims, UnobservedShadows};
use statecraft_environment::digest::digest_bytes;
use statecraft_environment::doctor::{Observed, Report, State, doctor};
use statecraft_environment::manifest::{Class, Entry, Manifest, Pins, Role, Source, SourceKind};
use statecraft_environment::plan::{Withholding, plan};
use statecraft_environment::time::FixedClock;
use std::collections::BTreeMap;
use std::path::Path;

const HARNESS: &str = "test-harness";
const CONFIG: &str = "spec-spine.toml";
const CONSTITUTION: &str = "standards/spec/constitution.md";
const TEMPLATE: &str = "standards/spec/templates/spec-template.md";
const ADOPTED_AT: &[u8] = b"[meta]\nrequired_version = \"=0.25.0\"\n";
const EDITED: &[u8] = b"[meta]\nrequired_version = \"=0.32.0\"\n";

/// The closed list as the governance layout spells it, for this test: the
/// caller of `doctor` supplies it (statecraft-home's `is_authored_input`).
fn listed(path: &str) -> bool {
    [
        CONFIG,
        "specs/000-bootstrap/spec.md",
        CONSTITUTION,
        "standards/spec/contract.md",
    ]
    .contains(&path)
}

fn entry(class: Class, role: Role, path: &str, bytes: &[u8]) -> Entry {
    Entry {
        path: path.into(),
        class,
        source: Source {
            kind: SourceKind::Template,
            identity: "statecraft-governance".into(),
        },
        digest: digest_bytes(bytes),
        bytes: bytes.len() as u64,
        written_at: "2026-09-25T03:47:30Z".into(),
        transfer: None,
        role,
    }
}

/// A target holding `files`, each recorded as `(class, role)` with the
/// digest of the bytes given.
fn target(files: &[(&str, Class, Role, &[u8])]) -> (tempfile::TempDir, Manifest) {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Manifest::new(Pins {
        product: "0.0.0".into(),
        spec_spine: "unpinned".into(),
        adapters: BTreeMap::new(),
        producer: None,
    });
    for (path, class, role, bytes) in files {
        write(dir.path(), path, bytes);
        m.upsert(entry(*class, *role, path, bytes));
    }
    (dir, m)
}

fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn diagnose(root: &Path, m: &Manifest, authored: &dyn Fn(&str) -> bool) -> Report {
    doctor(
        root,
        m,
        &[],
        &StaticProbe::new().with_harness(HARNESS),
        &ForeignClaims::none(),
        &UnobservedShadows,
        &Observed::default(),
        authored,
    )
    .unwrap()
}

fn state(report: &Report, path: &str) -> State {
    report
        .entries
        .iter()
        .find(|e| e.path == path)
        .unwrap_or_else(|| panic!("{path} not reported"))
        .state
        .clone()
}

/// R-1 and R-2: the defect as this repository meets it. The adopted
/// configuration's pin moved after adoption; `doctor` reports `customized`,
/// names both digests, adds a note, exits 0 and changes no byte.
#[test]
fn r1_r2_an_edited_adopted_authored_input_is_customized_and_not_a_finding() {
    let (dir, m) = target(&[
        (CONFIG, Class::Adopted, Role::Reference, ADOPTED_AT),
        (CONSTITUTION, Class::Adopted, Role::Reference, b"principles"),
    ]);
    let root = dir.path();
    write(root, CONFIG, EDITED);
    write(root, CONSTITUTION, b"principles, amended");
    let before = m.clone();

    let report = diagnose(root, &m, &listed);
    assert_eq!(
        state(&report, CONFIG),
        State::AdoptedCustomized {
            adopted: digest_bytes(ADOPTED_AT),
            found: digest_bytes(EDITED),
        }
    );
    assert_eq!(state(&report, CONFIG).word(), "customized");
    assert!(!state(&report, CONFIG).is_finding());
    assert_eq!(state(&report, CONSTITUTION).word(), "customized");
    assert!(!report.has_findings(), "{}", report.render());
    assert_eq!(report.exit_code(), 0);

    let rendered = report.render();
    assert!(
        rendered.contains(&format!(
            "customized {CONFIG} (adopted {}, found {})",
            digest_bytes(ADOPTED_AT),
            digest_bytes(EDITED)
        )),
        "{rendered}"
    );
    // R-2: one note, naming what the comparison is and is not.
    let notes: Vec<_> = report
        .notes
        .iter()
        .filter(|n| n.contains("observed at adoption"))
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", report.notes);
    assert!(notes[0].contains("information only"), "{}", notes[0]);

    // R-1: repairs and rewrites nothing.
    assert_eq!(std::fs::read(root.join(CONFIG)).unwrap(), EDITED);
    assert_eq!(m, before);
}

/// I-1: a managed reference that differs is `drifted` and a finding, even at
/// a path on the closed list (a configuration recorded before provenance),
/// and a managed authored input keeps its own words.
#[test]
fn i1_an_edited_managed_reference_is_still_drifted_and_a_finding() {
    let (dir, m) = target(&[
        (CONFIG, Class::Managed, Role::Reference, ADOPTED_AT),
        (TEMPLATE, Class::Managed, Role::Reference, b"template"),
        (CONSTITUTION, Class::Managed, Role::AuthoredInput, b"seed"),
    ]);
    let root = dir.path();
    write(root, CONFIG, EDITED);
    write(root, TEMPLATE, b"template, edited");
    write(root, CONSTITUTION, b"seed, edited");

    let report = diagnose(root, &m, &listed);
    assert_eq!(
        state(&report, CONFIG),
        State::Drifted {
            expected: digest_bytes(ADOPTED_AT),
            found: digest_bytes(EDITED),
        }
    );
    assert_eq!(state(&report, TEMPLATE).word(), "drifted");
    assert!(matches!(
        state(&report, CONSTITUTION),
        State::Customized { .. }
    ));
    assert_eq!(report.exit_code(), 1);
    assert!(
        !report
            .notes
            .iter()
            .any(|n| n.contains("observed at adoption")),
        "{:?}",
        report.notes
    );
}

/// I-2: an adopted entry off the list that differs is `drifted`; an adopted
/// authored input that is gone is `missing`; one that matches is `present`;
/// and a caller that supplies no list gets the behavior before this spec.
#[test]
fn i2_adopted_off_the_list_missing_or_without_a_list_is_unchanged() {
    let (dir, m) = target(&[
        (CONFIG, Class::Adopted, Role::Reference, ADOPTED_AT),
        (CONSTITUTION, Class::Adopted, Role::Reference, b"principles"),
        (TEMPLATE, Class::Adopted, Role::Reference, b"template"),
        ("scripts/adopted.sh", Class::Adopted, Role::Reference, b"x"),
    ]);
    let root = dir.path();
    write(root, TEMPLATE, b"template, edited");
    write(root, "scripts/adopted.sh", b"y");
    std::fs::remove_file(root.join(CONSTITUTION)).unwrap();

    let report = diagnose(root, &m, &listed);
    assert_eq!(state(&report, CONFIG), State::Present);
    assert_eq!(state(&report, CONSTITUTION), State::Missing);
    assert_eq!(state(&report, TEMPLATE).word(), "drifted");
    assert_eq!(state(&report, "scripts/adopted.sh").word(), "drifted");
    assert_eq!(report.exit_code(), 1);

    // Missing alone is still a finding.
    write(root, TEMPLATE, b"template");
    write(root, "scripts/adopted.sh", b"x");
    let report = diagnose(root, &m, &listed);
    assert_eq!(state(&report, CONSTITUTION), State::Missing);
    assert_eq!(report.exit_code(), 1);

    // No list supplied: an edited adopted configuration is `drifted`.
    write(root, CONSTITUTION, b"principles");
    write(root, CONFIG, EDITED);
    let report = diagnose(root, &m, &|_| false);
    assert_eq!(state(&report, CONFIG).word(), "drifted");
    assert_eq!(report.exit_code(), 1);
}

/// I-3: `env plan` (and so `env apply` and `env upgrade`, which plan the same
/// way) withholds an adopted path whatever its bytes, `env remove` leaves it,
/// and neither rewrites the digest recorded at adoption.
#[test]
fn i3_other_verbs_treat_an_edited_adopted_authored_input_as_before() {
    let (dir, m) = target(&[(CONFIG, Class::Adopted, Role::Reference, ADOPTED_AT)]);
    let root = dir.path();
    write(root, CONFIG, EDITED);
    m.write(root).unwrap();

    let declaration = Declaration {
        name: "governance".into(),
        harness: HARNESS.into(),
        version: "1".into(),
        files: vec![ManagedFile::authored_input(CONFIG, ADOPTED_AT.to_vec())],
        unexpressible: vec![],
        prerequisites: vec![],
    };
    let p = plan(
        root,
        Some(&m),
        &[declaration],
        &StaticProbe::new().with_harness(HARNESS),
        &ForeignClaims::none(),
    )
    .unwrap();
    assert!(!p.writes.iter().any(|w| w.path == CONFIG), "{p:?}");
    assert!(
        p.withheld
            .iter()
            .any(|w| w.path == CONFIG && matches!(w.reason, Withholding::Adopted)),
        "{p:?}"
    );

    remove(root, &FixedClock(1_700_000_000)).unwrap();
    assert_eq!(std::fs::read(root.join(CONFIG)).unwrap(), EDITED);
    let after = Manifest::read(root).unwrap();
    if let Some(after) = after {
        assert_eq!(
            after.entry(CONFIG).unwrap().digest,
            digest_bytes(ADOPTED_AT)
        );
    }
}
