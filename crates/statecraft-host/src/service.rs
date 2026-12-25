//! Host service pure logic (spec 175 sections 3.4 and 3.6).
//!
//! Callers observe the machine and perform registration. This module only
//! judges those observations, renders a unit and compares registration fields.

use std::io::Cursor;
use std::path::Path;

use plist::Value;
use update_verify::BUNDLE_NAME;

/// The platform whose service preconditions apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// macOS requires the installed application bundle.
    MacOs,
    /// Linux uses a systemd user unit.
    Linux,
}

/// Facts already observed by the caller before enabling a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preconditions {
    /// Either STATECRAFT_RUN_ID or STATECRAFT_ATTEMPT is set.
    pub inside_run_attempt: bool,
    /// The effective user id is zero.
    pub effective_user_is_root: bool,
    /// Standard input is a terminal.
    pub stdin_is_terminal: bool,
    /// Standard output is a terminal.
    pub stdout_is_terminal: bool,
    /// Host login has enrolled this host.
    pub enrolled: bool,
    /// The canonical executable is in the installed bundle.
    pub installed_from_bundle: bool,
}

/// The first unmet precondition in spec 175 section 3.4's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A run attempt cannot register a service.
    InsideRunAttempt,
    /// Root cannot register this user service.
    RootRefused,
    /// Both input and output must be terminals.
    TerminalRequired,
    /// Host login has not enrolled this host.
    NotEnrolled,
    /// The macOS executable is outside the installed bundle.
    NotInstalledFromBundle,
}

impl Refusal {
    /// The stable refusal word.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InsideRunAttempt => "inside-run-attempt",
            Self::RootRefused => "root-refused",
            Self::TerminalRequired => "terminal-required",
            Self::NotEnrolled => "not-enrolled",
            Self::NotInstalledFromBundle => "not-installed-from-bundle",
        }
    }
}

/// Check observed facts in the order required before confirmation.
pub fn check_preconditions(facts: &Preconditions, platform: Platform) -> Result<(), Refusal> {
    if facts.inside_run_attempt {
        Err(Refusal::InsideRunAttempt)
    } else if facts.effective_user_is_root {
        Err(Refusal::RootRefused)
    } else if !facts.stdin_is_terminal || !facts.stdout_is_terminal {
        Err(Refusal::TerminalRequired)
    } else if !facts.enrolled {
        Err(Refusal::NotEnrolled)
    } else if platform == Platform::MacOs && !facts.installed_from_bundle {
        Err(Refusal::NotInstalledFromBundle)
    } else {
        Ok(())
    }
}

/// Where the application bundle is installed.
pub fn installed_bundle() -> std::path::PathBuf {
    Path::new("/Applications").join(BUNDLE_NAME)
}

/// Whether the executable is the installed bundle's main executable.
/// The caller must canonicalize the executable path before passing it here.
pub fn installed_from_bundle(canonical_executable: &Path) -> bool {
    let expected = installed_bundle().join("Contents/MacOS/statecraft-cli");
    canonical_executable.as_os_str() == expected.as_os_str()
}

/// Accept exactly `enable`, optionally followed by one LF or CRLF.
pub fn confirms_enable(line: &str) -> bool {
    matches!(line, "enable" | "enable\n" | "enable\r\n")
}

/// Why a systemd unit cannot represent its supplied values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitError {
    /// The program path is not absolute.
    RelativeProgramPath,
    /// The program path contains a control character.
    ProgramControlCharacter,
    /// The program path contains a dollar sign.
    ProgramDollar,
    /// The LANG value contains a control character.
    LangControlCharacter,
}

/// Quote one value for a unit file: a percent sign starts a specifier, and a
/// quote or a backslash would end or change the quoted word.
fn quote_systemd(value: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in value.chars() {
        match ch {
            '%' => quoted.push_str("%%"),
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

/// Render `statecraft-host.service` with only the supplied LANG setting.
/// The program must be an absolute path with no control character and no
/// dollar sign: systemd expands variables in the arguments it passes but not
/// in the path it executes, so no one spelling serves both. LANG must also
/// have no control characters. No machine state is read.
pub fn render_linux_unit(program: &str, lang: Option<&str>) -> Result<String, UnitError> {
    if !Path::new(program).is_absolute() {
        return Err(UnitError::RelativeProgramPath);
    }
    if program.chars().any(char::is_control) {
        return Err(UnitError::ProgramControlCharacter);
    }
    if program.contains('$') {
        return Err(UnitError::ProgramDollar);
    }
    if lang.is_some_and(|value| value.chars().any(char::is_control)) {
        return Err(UnitError::LangControlCharacter);
    }
    // A stop signals the worker alone, which finishes its act within spec
    // 176's bound; what is left is killed after it (spec 185 section 3.3).
    let mut unit = format!(
        "[Unit]\nStartLimitIntervalSec=0\n\n[Service]\nExecStart={} host run\nRestart=always\nRestartSec=10\nKillMode=mixed\nTimeoutStopSec=30\n",
        quote_systemd(program)
    );
    if let Some(lang) = lang {
        unit.push_str("Environment=");
        unit.push_str(&quote_systemd(&format!("LANG={lang}")));
        unit.push('\n');
    }
    unit.push_str("\n[Install]\nWantedBy=default.target\n");
    Ok(unit)
}

/// An invalid property list or a changed registration field (section 3.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceChanged;

impl ServiceChanged {
    /// The stable refusal word for an update that cannot keep registration.
    pub const fn as_str(self) -> &'static str {
        "service-changed"
    }
}

/// Refuse invalid dictionaries or changes to the three registration fields.
/// Other keys do not affect this comparison. Both XML and binary plists work.
pub fn check_service_unchanged(installed: &[u8], staged: &[u8]) -> Result<(), ServiceChanged> {
    let installed = Value::from_reader(Cursor::new(installed)).map_err(|_| ServiceChanged)?;
    let staged = Value::from_reader(Cursor::new(staged)).map_err(|_| ServiceChanged)?;
    let installed = installed.as_dictionary().ok_or(ServiceChanged)?;
    let staged = staged.as_dictionary().ok_or(ServiceChanged)?;
    for key in ["Label", "BundleProgram", "ProgramArguments"] {
        if installed.get(key) != staged.get(key) {
            return Err(ServiceChanged);
        }
    }
    Ok(())
}
