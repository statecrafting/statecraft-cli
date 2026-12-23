//! Host service and bundle contracts (spec 175 sections 3.3, 3.4 and 3.6).

use std::io::Cursor;
use std::path::Path;

use plist::{Dictionary, Value};
use statecraft_host::service::{
    Platform, Preconditions, Refusal, ServiceChanged, UnitError, check_preconditions,
    check_service_unchanged, confirms_enable, installed_from_bundle, render_linux_unit,
};

const INFO: &[u8] = include_bytes!("../../../packaging/macos/Info.plist");
const WORKER: &[u8] = include_bytes!("../../../packaging/macos/ing.statecraft.app.worker.plist");
const ENTITLEMENTS: &[u8] = include_bytes!("../../../packaging/macos/entitlements.plist");

#[test]
fn preconditions_cover_every_combination_in_table_order() {
    for platform in [Platform::MacOs, Platform::Linux] {
        for bits in 0..64 {
            let facts = Preconditions {
                inside_run_attempt: bits & 1 != 0,
                effective_user_is_root: bits & 2 != 0,
                stdin_is_terminal: bits & 4 != 0,
                stdout_is_terminal: bits & 8 != 0,
                enrolled: bits & 16 != 0,
                installed_from_bundle: bits & 32 != 0,
            };
            let failures = [
                (facts.inside_run_attempt, Refusal::InsideRunAttempt),
                (facts.effective_user_is_root, Refusal::RootRefused),
                (
                    !facts.stdin_is_terminal || !facts.stdout_is_terminal,
                    Refusal::TerminalRequired,
                ),
                (!facts.enrolled, Refusal::NotEnrolled),
                (
                    platform == Platform::MacOs && !facts.installed_from_bundle,
                    Refusal::NotInstalledFromBundle,
                ),
            ];
            let expected = failures
                .into_iter()
                .find_map(|(fails, reason)| fails.then_some(reason))
                .map_or(Ok(()), Err);
            assert_eq!(check_preconditions(&facts, platform), expected, "{facts:?}");
        }
    }
    for (refusal, word) in [
        (Refusal::InsideRunAttempt, "inside-run-attempt"),
        (Refusal::RootRefused, "root-refused"),
        (Refusal::TerminalRequired, "terminal-required"),
        (Refusal::NotEnrolled, "not-enrolled"),
        (Refusal::NotInstalledFromBundle, "not-installed-from-bundle"),
    ] {
        assert_eq!(refusal.as_str(), word);
    }
}

#[test]
fn only_the_installed_main_executable_is_accepted() {
    assert!(installed_from_bundle(Path::new(
        "/Applications/Statecraft.app/Contents/MacOS/statecraft-cli"
    )));
    for path in [
        "Applications/Statecraft.app/Contents/MacOS/statecraft-cli",
        "/Users/me/Applications/Statecraft.app/Contents/MacOS/statecraft-cli",
        "/Applications/Other.app/Contents/MacOS/statecraft-cli",
        "/Applications/Statecraft.app/Contents/MacOS/statecraft-host-worker",
        "/Applications/Statecraft.app/Contents/MacOS/sub/statecraft-cli",
        "/Applications/Statecraft.app/Contents/MacOS/statecraft-cli/child",
        "/Applications/Statecraft.app/Contents/MacOS/statecraft-cli-other",
        "/Applications/Statecraft.app/Contents/MacOS/./statecraft-cli",
        "/Applications/Statecraft.app/Contents/MacOS/statecraft-cli/",
        "/usr/local/bin/statecraft-cli",
        "",
    ] {
        assert!(!installed_from_bundle(Path::new(path)), "{path}");
    }
}

#[test]
fn confirmation_is_exactly_one_enable_line() {
    for line in ["enable", "enable\n", "enable\r\n"] {
        assert!(confirms_enable(line), "{line:?}");
    }
    for line in [
        "",
        "\n",
        "\r\n",
        "Enable",
        "ENABLE",
        " enable",
        "enable ",
        "enable\r",
        "enable\n\n",
        "enable\r\n\r\n",
        "enable\nenable",
        "enable\t",
        "enable\0",
    ] {
        assert!(!confirms_enable(line), "{line:?}");
    }
}

#[test]
fn linux_unit_text_is_exact() {
    assert_eq!(
        render_linux_unit("/usr/local/bin/statecraft-cli", Some("en_US.UTF-8")).unwrap(),
        "[Unit]\nStartLimitIntervalSec=0\n\n[Service]\n\
         ExecStart=\"/usr/local/bin/statecraft-cli\" host run\n\
         Restart=always\nRestartSec=10\nKillMode=mixed\nTimeoutStopSec=30\nEnvironment=\"LANG=en_US.UTF-8\"\n\
         \n[Install]\nWantedBy=default.target\n"
    );
    assert_eq!(
        render_linux_unit("/opt/statecraft-cli", None).unwrap(),
        "[Unit]\nStartLimitIntervalSec=0\n\n[Service]\n\
         ExecStart=\"/opt/statecraft-cli\" host run\n\
         Restart=always\nRestartSec=10\nKillMode=mixed\nTimeoutStopSec=30\n\n[Install]\nWantedBy=default.target\n"
    );
}

#[test]
fn systemd_values_are_quoted_without_expansion() {
    let unit = render_linux_unit(
        "/opt/a b/\"quoted\"\\%n's-cli",
        Some("a b\"\\%n${HOME}$USER's"),
    )
    .unwrap();
    assert!(unit.contains("ExecStart=\"/opt/a b/\\\"quoted\\\"\\\\%%n's-cli\" host run\n"));
    assert!(unit.contains("Environment=\"LANG=a b\\\"\\\\%%n${HOME}$USER's\"\n"));
    assert!(
        render_linux_unit("/bin/cli", Some(""))
            .unwrap()
            .contains("Environment=\"LANG=\"\n")
    );
}

#[test]
fn relative_paths_dollar_signs_and_all_control_characters_are_refused() {
    for program in ["/opt/$HOME/cli", "/opt/a$/cli"] {
        assert_eq!(
            render_linux_unit(program, None),
            Err(UnitError::ProgramDollar)
        );
    }
    for program in ["", "statecraft-cli", "./cli", "../cli", "~/cli"] {
        assert_eq!(
            render_linux_unit(program, None),
            Err(UnitError::RelativeProgramPath)
        );
    }
    for ch in (0..=0x9f)
        .filter_map(char::from_u32)
        .filter(|ch| ch.is_control())
    {
        assert_eq!(
            render_linux_unit(&format!("/bin/{ch}cli"), None),
            Err(UnitError::ProgramControlCharacter),
            "{ch:?}"
        );
        assert_eq!(
            render_linux_unit("/bin/cli", Some(&format!("en{ch}US"))),
            Err(UnitError::LangControlCharacter),
            "{ch:?}"
        );
    }
}

fn parse(bytes: &[u8]) -> Value {
    Value::from_reader(Cursor::new(bytes)).unwrap()
}

fn dictionary(entries: &[(&str, Value)]) -> Value {
    Value::Dictionary(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

#[test]
fn packaging_has_exactly_the_required_keys_and_values() {
    assert_eq!(
        parse(INFO),
        dictionary(&[
            ("CFBundleIdentifier", string("ing.statecraft.app")),
            ("CFBundleExecutable", string("statecraft-cli")),
            ("CFBundleName", string("Statecraft")),
            ("CFBundlePackageType", string("APPL")),
            ("CFBundleInfoDictionaryVersion", string("6.0")),
            ("LSUIElement", Value::Boolean(true)),
            ("LSMinimumSystemVersion", string("13.0")),
            ("CFBundleShortVersionString", string("@VERSION@")),
            ("CFBundleVersion", string("@VERSION@")),
        ])
    );
    assert_eq!(
        parse(WORKER),
        dictionary(&[
            ("Label", string("ing.statecraft.app.worker")),
            ("BundleProgram", string(update_verify::WORKER_IN_BUNDLE),),
            (
                "ProgramArguments",
                Value::Array(vec![
                    string("statecraft-host-worker"),
                    string("host"),
                    string("run")
                ]),
            ),
            ("RunAtLoad", Value::Boolean(true)),
            ("KeepAlive", Value::Boolean(true)),
            ("ThrottleInterval", Value::Integer(10.into())),
            (
                "EnvironmentVariables",
                dictionary(&[("LANG", string("en_US.UTF-8"))]),
            ),
        ])
    );
    assert_eq!(parse(ENTITLEMENTS), Value::Dictionary(Dictionary::new()));
}

fn xml(value: &Value) -> Vec<u8> {
    let mut bytes = Vec::new();
    value.to_writer_xml(&mut bytes).unwrap();
    bytes
}

#[test]
fn registration_changes_and_missing_keys_are_refused_in_both_directions() {
    assert_eq!(ServiceChanged.as_str(), "service-changed");
    for key in ["Label", "BundleProgram", "ProgramArguments"] {
        let mut changed = parse(WORKER);
        changed
            .as_dictionary_mut()
            .unwrap()
            .insert(key.into(), string("changed"));
        let mut missing = parse(WORKER);
        missing.as_dictionary_mut().unwrap().remove(key);
        for other in [xml(&changed), xml(&missing)] {
            assert_eq!(
                check_service_unchanged(WORKER, &other),
                Err(ServiceChanged),
                "{key}"
            );
            assert_eq!(
                check_service_unchanged(&other, WORKER),
                Err(ServiceChanged),
                "{key}"
            );
        }
    }
    for arguments in [
        vec![
            string("statecraft-host-worker"),
            string("run"),
            string("host"),
        ],
        vec![string("statecraft-host-worker"), string("host")],
        vec![
            string("statecraft-host-worker"),
            string("host"),
            string("run"),
            string("extra"),
        ],
    ] {
        let mut changed = parse(WORKER);
        changed
            .as_dictionary_mut()
            .unwrap()
            .insert("ProgramArguments".into(), Value::Array(arguments));
        assert_eq!(
            check_service_unchanged(WORKER, &xml(&changed)),
            Err(ServiceChanged)
        );
    }
}

#[test]
fn malformed_and_non_dictionary_plists_are_always_refused() {
    for bad in [
        Vec::new(),
        b"not a plist".to_vec(),
        b"<plist><dict>".to_vec(),
        xml(&string("text")),
        xml(&Value::Array(Vec::new())),
        xml(&Value::Boolean(true)),
    ] {
        assert_eq!(check_service_unchanged(WORKER, &bad), Err(ServiceChanged));
        assert_eq!(check_service_unchanged(&bad, WORKER), Err(ServiceChanged));
        assert_eq!(check_service_unchanged(&bad, &bad), Err(ServiceChanged));
    }
}

#[test]
fn other_keys_and_serialization_do_not_change_registration() {
    assert_eq!(check_service_unchanged(WORKER, WORKER), Ok(()));
    assert_eq!(check_service_unchanged(ENTITLEMENTS, ENTITLEMENTS), Ok(()));
    let mut changed = parse(WORKER);
    let dict = changed.as_dictionary_mut().unwrap();
    dict.remove("RunAtLoad");
    dict.insert("KeepAlive".into(), Value::Boolean(false));
    dict.insert("ThrottleInterval".into(), Value::Integer(20.into()));
    dict.insert("EnvironmentVariables".into(), Dictionary::new().into());
    dict.insert("Extra".into(), string("ignored"));
    assert_eq!(check_service_unchanged(WORKER, &xml(&changed)), Ok(()));
    assert_eq!(check_service_unchanged(&xml(&changed), WORKER), Ok(()));
    let mut binary = Vec::new();
    parse(WORKER).to_writer_binary(&mut binary).unwrap();
    assert_eq!(check_service_unchanged(WORKER, &binary), Ok(()));
}
