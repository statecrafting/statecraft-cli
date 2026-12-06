//! Spec 047 section 3.4: a fixture adapter with a different declaration
//! proves the seam.
//!
//! It declares no stream witness, no print-mode hooks and no sidecar, and
//! sets its tool classes (spec 089 section 3.1). Through
//! [`Needs::launch`] and [`fit`], the code `run` reads for every adapter, a
//! witnessed run with it is refused naming `stream_witness`, and a plain run
//! is admitted. It runs no provider, and nothing here asks which adapter it is.

use statecraft_adapter::capabilities::{
    AdapterCapabilities, Field, Needs, REASON, TOOL_SET_EXCEEDED, ToolClass, Unregistered, fit,
    register,
};
use statecraft_adapter::witness::posture::Requirement;

/// The fixture's declaration, supplied as data, so registration is exercised.
fn fixture() -> AdapterCapabilities {
    register(&serde_json::json!({
        "streamWitness": false,
        "printModeHooks": false,
        "wireSidecar": false,
        "perRunConfigDir": true,
        "settingsFileTransport": true,
        "versionField": null,
        "toolClasses": {
            "reading": ["look"],
            "writing": ["put"],
            "executing": ["exec"],
        },
        "hookFailure": null,
    }))
    .expect("the fixture sets every field")
}

const REQUIRED: Requirement = Requirement {
    requested: true,
    required: true,
};

const REQUESTED: Requirement = Requirement {
    requested: true,
    required: false,
};

#[test]
fn a_witnessed_run_is_refused_naming_stream_witness() {
    let fitted = fit(&fixture(), &Needs::launch(REQUIRED, false));
    let refusal = fitted.refusal("fixture-adapter").expect("refused");
    assert_eq!(refusal.fields, [Field::StreamWitness, Field::WireSidecar]);
    let text = refusal.to_string();
    assert!(text.starts_with(REASON), "{text}");
    assert!(text.contains("stream_witness"), "{text}");
    assert!(text.contains("before spawn"), "{text}");
}

#[test]
fn a_plain_run_is_admitted() {
    let fitted = fit(&fixture(), &Needs::launch(Requirement::DEFAULT, false));
    assert!(!fitted.refuses(), "{fitted:?}");
    assert!(fitted.degraded.is_empty());
    assert_eq!(
        fitted.witness_requirement(Requirement::DEFAULT),
        Requirement::DEFAULT
    );
}

#[test]
fn a_run_that_only_requests_a_witness_runs_degraded_and_unwitnessed() {
    let fitted = fit(&fixture(), &Needs::launch(REQUESTED, false));
    assert!(!fitted.refuses());
    assert_eq!(fitted.degraded, [Field::StreamWitness, Field::WireSidecar]);
    assert_eq!(fitted.witness_requirement(REQUESTED), Requirement::DEFAULT);
}

#[test]
fn a_managed_run_is_refused_naming_print_mode_hooks() {
    let fitted = fit(&fixture(), &Needs::launch(Requirement::DEFAULT, true));
    let refusal = fitted.refusal("fixture-adapter").expect("refused");
    assert_eq!(refusal.fields, [Field::PrintModeHooks]);
}

#[test]
fn a_declaration_with_a_field_unset_is_refused_at_registration() {
    let refused = register(&serde_json::json!({
        "printModeHooks": false,
        "wireSidecar": false,
        "perRunConfigDir": true,
        "settingsFileTransport": true,
        "versionField": null,
        "toolClasses": null,
    }));
    assert_eq!(
        refused,
        Err(Unregistered::Unset {
            field: "stream_witness"
        })
    );
}

/// The fixture's declaration as data, with `toolClasses` replaced.
fn with_tool_classes(classes: Option<serde_json::Value>) -> serde_json::Value {
    let mut value = serde_json::to_value(fixture()).unwrap();
    let object = value.as_object_mut().unwrap();
    match classes {
        Some(classes) => object.insert("toolClasses".into(), classes),
        None => object.remove("toolClasses"),
    };
    value
}

fn refused_tool_classes(classes: serde_json::Value) -> String {
    match register(&with_tool_classes(Some(classes))) {
        Err(Unregistered::Refused { field, detail }) => {
            assert_eq!(field, "tool_classes");
            detail
        }
        other => panic!("expected a refusal of tool_classes, got {other:?}"),
    }
}

/// Spec 089 R-1 and V-1: an absent member is unset and refused; an explicit
/// null registers as none.
#[test]
fn tool_classes_absent_is_refused_and_null_registers_as_none() {
    assert_eq!(
        register(&with_tool_classes(None)),
        Err(Unregistered::Unset {
            field: "tool_classes"
        })
    );
    let none = register(&with_tool_classes(Some(serde_json::Value::Null))).expect("registers");
    assert_eq!(none.tool_classes, None);
    assert!(!none.declares(Field::ToolClasses));
    assert!(fixture().declares(Field::ToolClasses));
}

/// Spec 089 R-1: a tool in two classes, a repeated name, an empty name and a
/// missing or unknown member are each refused, naming what was refused.
#[test]
fn tool_classes_registration_refuses_what_section_3_1_names() {
    let classes = |reading: &[&str], writing: &[&str], executing: &[&str]| serde_json::json!({"reading": reading, "writing": writing, "executing": executing});
    let twice = refused_tool_classes(classes(&["look"], &["look"], &[]));
    assert!(
        twice.contains("`look`") && twice.contains("`reading`"),
        "{twice}"
    );
    assert!(twice.contains("`writing`"), "{twice}");
    let repeated = refused_tool_classes(classes(&[], &[], &["exec", "exec"]));
    assert!(repeated.contains("`exec` twice"), "{repeated}");
    let empty = refused_tool_classes(classes(&["look", ""], &[], &[]));
    assert!(empty.contains("empty tool name"), "{empty}");
    let missing = refused_tool_classes(serde_json::json!({"reading": [], "writing": []}));
    assert!(missing.contains("`executing`"), "{missing}");
    let unknown = refused_tool_classes(
        serde_json::json!({"reading": [], "writing": [], "executing": [], "asking": []}),
    );
    assert!(unknown.contains("`asking`"), "{unknown}");
    // A list may be empty.
    let empty_lists = register(&with_tool_classes(Some(classes(&[], &[], &[])))).unwrap();
    assert_eq!(
        empty_lists.tool_classes.unwrap().reading,
        Vec::<String>::new()
    );
}

/// Spec 089 I-1: a tool the declaration names in no class is executing, and
/// a session restricted to reading is checked against the reading class
/// only.
#[test]
fn tool_classes_name_an_unnamed_tool_executing_and_check_a_restricted_set() {
    let classes = fixture().tool_classes.unwrap();
    assert_eq!(classes.class_of("look"), ToolClass::Reading);
    assert_eq!(classes.class_of("put"), ToolClass::Writing);
    assert_eq!(classes.class_of("exec"), ToolClass::Executing);
    assert_eq!(classes.class_of("never-declared"), ToolClass::Executing);
    assert_eq!(
        classes.check_restricted(Some(&["look".to_string()])),
        Ok(())
    );
    let given = ["put".to_string(), "look".to_string(), "other".to_string()];
    let e = classes.check_restricted(Some(&given)).unwrap_err();
    assert_eq!(e.offending, ["other", "put"]);
    assert!(e.to_string().starts_with(TOOL_SET_EXCEEDED));
    assert!(classes.check_restricted(None).unwrap_err().absent);
}

/// Spec 089 R-2: a caller that needs the classes of an adapter that declares
/// none is refused `capability-undeclared` naming `tool_classes`.
#[test]
fn tool_classes_a_caller_needing_none_is_refused_capability_undeclared() {
    let none = register(&with_tool_classes(Some(serde_json::Value::Null))).unwrap();
    let refusal = none.require_tool_classes("fixture-adapter").unwrap_err();
    assert_eq!(refusal.fields, [Field::ToolClasses]);
    let text = refusal.to_string();
    assert!(text.starts_with(REASON), "{text}");
    assert!(text.contains("tool_classes"), "{text}");
    assert!(text.contains("before spawn"), "{text}");
    assert!(fixture().require_tool_classes("fixture-adapter").is_ok());
}

/// Spec 089 section 3.3: a restricted request requires `tool-allowlist`, once.
#[test]
fn tool_classes_a_restricted_request_requires_tool_allowlist() {
    use statecraft_adapter::capability::{Capability, Requested};
    use statecraft_adapter::protocol::{AttemptIdentity, Request};
    let request = Request {
        workspace: std::path::PathBuf::from("/w"),
        base_commit: "0".repeat(40),
        prompt: Vec::new(),
        capabilities: Requested::none().requiring(Capability::ToolAllowlist),
        deadline_seconds: 1,
        attempt: AttemptIdentity {
            run_id: "r".into(),
            number: 1,
        },
        context: None,
        documentation: None,
        restricted_to_reading: false,
    };
    let plain = serde_json::to_value(&request).unwrap();
    assert!(plain.get("restrictedToReading").is_none());
    let restricted = request.restrict_to_reading();
    assert!(restricted.restricted_to_reading);
    assert_eq!(
        restricted.capabilities.required,
        [Capability::ToolAllowlist]
    );
    let value = serde_json::to_value(&restricted).unwrap();
    assert_eq!(value["restrictedToReading"], true);
}
