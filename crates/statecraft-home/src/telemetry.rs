//! Where spans are exported (spec 097 section 3.1).
//!
//! `telemetry.otlp` lives in `home.json`, the operator's layer of spec 002
//! section 3.16, and nowhere else: a committed declaration could otherwise
//! send a contributor's run data anywhere. The member's shape is the trace
//! crate's to validate; this module says which layer may supply it.

use crate::home::Personal;
use statecraft_environment::manifest::Project;
use statecraft_trace::config::{self, Otlp};

/// Why the configuration could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The project declaration carries a `telemetry` member.
    ProjectLayer,
    /// `home.json`'s `telemetry` member is outside section 3.1's table.
    Invalid(config::Refusal),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::ProjectLayer => f.write_str(
                "telemetry: the project declaration cannot supply it; where records are sent \
                 is the operator's choice, in home.json",
            ),
            Refusal::Invalid(r) => write!(f, "home.json {r}"),
        }
    }
}

impl std::error::Error for Refusal {}

/// The export configuration in effect: `None` when `home.json` names no
/// endpoint, which means nothing is projected or sent.
///
/// # Errors
///
/// [`Refusal::ProjectLayer`] when `project` carries `telemetry`, whatever
/// `home.json` says; [`Refusal::Invalid`] when `home.json`'s member is
/// malformed.
pub fn configured(personal: &Personal, project: Option<&Project>) -> Result<Option<Otlp>, Refusal> {
    if project.is_some_and(|p| p.telemetry.is_some()) {
        return Err(Refusal::ProjectLayer);
    }
    match &personal.telemetry {
        None => Ok(None),
        Some(member) => config::parse(member).map_err(Refusal::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::Layout;
    use serde_json::json;

    fn personal(telemetry: Option<serde_json::Value>) -> Personal {
        Personal {
            telemetry,
            ..Personal::default()
        }
    }

    const OTLP: &str = r#"{"otlp":{"endpoint":"http://127.0.0.1:4318","encoding":"json"}}"#;

    /// R-1: no member, nothing configured.
    #[test]
    fn r1_no_member_configures_nothing() {
        assert_eq!(configured(&personal(None), None), Ok(None));
        assert_eq!(
            configured(&personal(Some(json!({}))), Some(&Project::default())),
            Ok(None)
        );
    }

    #[test]
    fn the_operator_layer_configures_the_endpoint() {
        let otlp = configured(&personal(Some(serde_json::from_str(OTLP).unwrap())), None)
            .unwrap()
            .unwrap();
        assert_eq!(otlp.traces_url(), "http://127.0.0.1:4318/v1/traces");
    }

    #[test]
    fn a_malformed_member_is_refused_naming_it() {
        let refusal = configured(
            &personal(Some(
                json!({ "otlp": { "endpoint": "http://h", "encoding": "protobuf" } }),
            )),
            None,
        )
        .unwrap_err();
        assert!(
            refusal
                .to_string()
                .starts_with("home.json telemetry.otlp.encoding")
        );
    }

    /// Section 3.1: the project layer cannot supply `telemetry`, even when
    /// home.json supplies it too, and the refusal names the layer.
    #[test]
    fn the_project_layer_is_refused() {
        let project: Project = serde_json::from_str(&format!(r#"{{"telemetry":{OTLP}}}"#)).unwrap();
        for home in [None, Some(serde_json::from_str(OTLP).unwrap())] {
            let refusal = configured(&personal(home), Some(&project)).unwrap_err();
            assert_eq!(refusal, Refusal::ProjectLayer);
            assert!(refusal.to_string().contains("project declaration"));
        }
        // Even `null` is a member the layer may not carry.
        let null: Project = serde_json::from_str(r#"{"telemetry":null}"#).unwrap();
        assert_eq!(
            configured(&personal(None), Some(&null)),
            Err(Refusal::ProjectLayer)
        );
    }

    /// R-1: a home.json without the member is written byte-identically, and
    /// one with it reads back as written.
    #[test]
    fn home_json_round_trips_with_and_without_the_member() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        Personal::default().write(&layout).unwrap();
        let bytes = std::fs::read_to_string(layout.personal_file()).unwrap();
        assert!(!bytes.contains("telemetry"));

        let with = personal(Some(serde_json::from_str(OTLP).unwrap()));
        with.write(&layout).unwrap();
        assert_eq!(Personal::read(&layout).unwrap(), with);
    }
}
