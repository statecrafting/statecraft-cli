//! The command tree, and the rule that a command is only a binding.
//!
//! Spec 006 sections 3.1 and 3.2. A command parses arguments, calls exactly one
//! library operation, renders the value it returns, and maps it to an exit code.
//! **It contains no rule the owning spec did not state.**
//!
//! Verbs owned by specs 003 to 005 join this tree as each is bound, by an
//! `extends` edge from spec 006 naming that spec. A verb is added by the change
//! that binds it, never ahead of it: a command that prints "not implemented" is
//! a worse answer than a command that does not exist, because only one of them
//! is discoverable as absent.

use serde::{Deserialize, Serialize};

/// A verb this binary has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
#[serde(rename_all = "kebab-case")]
pub enum Verb {
    /// `project register <path>`
    ProjectRegister,
    /// `project list`
    ProjectList,
    /// `project specs <path>` (spec 192 section 3.1).
    ProjectSpecs,
    /// `project arm <path>`
    ProjectArm,
    /// `project disarm <path>`
    ProjectDisarm,
    /// `env plan`
    EnvPlan,
    /// `env apply`
    EnvApply,
    /// `env upgrade`
    EnvUpgrade,
    /// `env remove`
    EnvRemove,
    /// `doctor`
    Doctor,
    /// `work list <path>`
    WorkList,
    /// `work show <path> <id>`
    WorkShow,
    /// `run <path> <id> [--account <label>]`
    Run,
    /// `run list <path>`
    RunList,
    /// `run supervision <path>` (spec 125 section 3.6)
    RunSupervision,
    /// `run show <path> <run>`
    RunShow,
    /// `run report <path> | --all-projects [--since <date>] [--until <date>] [--loop]`
    RunReport,
    /// `accept <path> <run>`
    Accept,
    /// `home show`
    HomeShow,
    /// `home plan`
    HomePlan,
    /// `home apply`
    HomeApply,
    /// `init plan <path>`
    InitPlan,
    /// `init apply <path>`
    InitApply,
    /// `migrate plan <path>`
    MigratePlan,
    /// `migrate apply <path>`
    MigrateApply,
    /// `project enroll <path> <team>`
    ProjectEnroll,
    /// `project unenroll <path>`
    ProjectUnenroll,
    /// `config show <path>`
    ConfigShow,
    /// `approval grant <path> <subject> <operator> <reason...>`
    ApprovalGrant,
    /// `approval show <path> <subject>`
    ApprovalShow,
    /// `harness show <path>`
    HarnessShow,
    /// `harness upgrade <path>`
    HarnessUpgrade,
    /// `session payload`
    SessionPayload,
    /// `startup record <path> <session-id>`
    StartupRecord,
    /// `startup capture <path> <control> <capture-dir>`
    StartupCapture,
    /// `startup qualify <path> <session-id> <capture-dir>`
    StartupQualify,
    /// `startup show <path> <run-id> [--attempt <n>] [--output stderr]`
    StartupShow,
    /// `startup trial <path> (--provider-session | --synthetic) [--deadline <s>]`
    StartupTrial,
    /// `override grant <path> <spec-id> <operator> <reason...>`
    OverrideGrant,
    /// `override revoke <path> <spec-id> <operator> <reason...>`
    OverrideRevoke,
    /// `override show <path>`
    OverrideShow,
    /// `override recover <path> [<choice> <journal-digest> <authority-digest> <operator> <reason...>]`
    OverrideRecover,
    /// `run reconcile <path> <run-id> <attempt> <finding> <launch-state> <operator> <reason...>`
    RunReconcile,
    /// `transfer plan <path> <file> <from> <to>`
    TransferPlan,
    /// `transfer apply <path> <file> <from> <to> <plan-id> <operator> <reason...>`
    TransferApply,
    /// `transfer revert <path> <transfer-id> <operator> <reason...>`
    TransferRevert,
    /// `trust root-generate --out <seed> --public-out <public> --confirm-new-root`
    TrustRootGenerate,
    /// `trust issuer-sign --kind <kind> --seed-file <seed> ...`
    TrustIssuerSign,
    /// `trust issuer-verify --kind <kind> --root-public <public> ...`
    TrustIssuerVerify,
    /// `host key init`
    HostKeyInit,
    /// `host key show`
    HostKeyShow,
    /// `host key request --out <path>`
    HostKeyRequest,
    /// `host key rotate`
    HostKeyRotate,
    /// `host key verify <path>`
    HostKeyVerify,
    /// `host commit-key init`
    HostCommitKeyInit,
    /// `host commit-key show`
    HostCommitKeyShow,
    /// `host commit-key request --out <path>`
    HostCommitKeyRequest,
    /// `delegate identity init --client <id>`
    DelegateIdentityInit,
    /// `delegate identity show`
    DelegateIdentityShow,
    /// `delegate identity remove`
    DelegateIdentityRemove,
    /// `host login --hub <origin> [--issuer-root <file>]`
    HostLogin,
    /// `host logout`
    HostLogout,
    /// `host status`
    HostStatus,
    /// `host notify <auto|always|never>` (spec 181).
    HostNotify,
    /// `host run` (spec 121 section 3.4).
    HostRun,
    /// `host service enable` (spec 175 section 3.4).
    HostServiceEnable,
    /// `host service status`
    HostServiceStatus,
    /// `host service disable`
    HostServiceDisable,
    /// `pane start <path> --tool <tool> [--name <suffix>] [--bypass]` (spec 194).
    PaneStart,
    /// `pane list`
    PaneList,
    /// `pane attach <pane>`
    PaneAttach,
    /// `pane show <pane> [--lines <n>]`
    PaneShow,
    /// `pane stop <pane>`
    PaneStop,
    /// `provider account add` (spec 168).
    ProviderAccountAdd,
    /// `provider account list` (spec 168).
    ProviderAccountList,
    /// `provider account set` (spec 168).
    ProviderAccountSet,
    /// `provider account remove` (spec 168).
    ProviderAccountRemove,
    /// `provider pool rule` (spec 168).
    ProviderPoolRule,
    /// `provider token set` (the token on standard input)
    ProviderTokenSet,
    /// `provider token clear`
    ProviderTokenClear,
    /// `provider token show`
    ProviderTokenShow,
    /// `provider compare <captures-dir> --corpus <corpus-dir>`
    ProviderCompare,
    /// `provider capture <out-dir>`, which spends provider usage
    ProviderCapture,
    /// `provider qualify <captures-dir> --corpus <corpus-dir>`
    ProviderQualify,
    /// `hosted login <path> [--cell <origin>]`
    HostedLogin,
    /// `hosted logout <path> [--cell <origin>]`
    HostedLogout,
    /// `hosted submit <path> --receipt <file> [--plan]`
    HostedSubmit,
    /// `hosted submit-records <path> [--run <run-id>] [--plan] ...`
    HostedSubmitRecords,
    /// `hosted decision <path> --revision <id> --root-set <file> ...`
    HostedDecision,
    /// `events login` (spec 182)
    EventsLogin,
    /// `events logout`
    EventsLogout,
    /// `events show <path>`
    EventsShow,
    /// `observe <path> [--ref <ref>]`
    Observe,
    /// `observe show <path> [--ref <ref>]`
    ObserveShow,
    /// `proposal list <path>`
    ProposalList,
    /// `proposal show <path> <id>`
    ProposalShow,
    /// `proposal dismiss <path> <id> <operator> <reason...>`
    ProposalDismiss,
    /// `proposal acknowledge <path> <id> <operator>`
    ProposalAcknowledge,
    /// `proposal admit <path> <id> <operator> <reason...>`
    ProposalAdmit,
    /// `review status <pr>`
    ReviewStatus,
    /// `land wait <pr>...`
    LandWait,
    /// `land arm <pr>`
    LandArm,
    /// `land push <pr>`
    LandPush,
    /// `land restack <pr>` or `land restack --chain <pr>...`
    LandRestack,
    /// `land status`
    LandStatus,
    /// `land cancel-superseded`
    LandCancelSuperseded,
    /// `run lease <path> <run-id> <acquire|release|break> ...`
    RunLease,
    /// `run op <path> <run-id> <retry|continue|abort> <controller> <lease> <key> <version> [<reason...>]`
    RunOp,
    /// `run events <path> <run-id> [--after <cursor>]`
    RunEvents,
    /// `halt <path> [--scope <scope>]... <operator> <reason...>`
    Halt,
    /// `resume <path> [--scope <scope>]... <operator> <reason...>`
    Resume,
    /// `act verify <record> --policy <policy> --reason <reason> ...`
    ActVerify,
    /// `admission dry-run --bundle <file> --policy <file>`
    AdmissionDryRun,
    /// `input note <path> <run-id> <author> <reason> <expires-in-seconds> <body...>`
    InputNote,
    /// `input command <path> <run-id> <controller> <lease> <key> <version> <author> <reason> <expires-in-seconds> <body...>`
    InputCommand,
    /// `review show <path> <run-id>`
    ReviewShow,
    /// `review list <path>` (spec 125 section 3.3)
    ReviewList,
    /// `review decide <path> <run-id>`
    ReviewDecide,
    /// `review land <path> <run-id> <operator> <reason...>`
    ReviewLand,
    /// `review hold <path> <run-id> <operator> <reason...> [--finding <id>]...`
    ReviewHold,
    /// `loop show <path>`
    LoopShow,
    /// `review run <path> <run-id> [--check <name>]... [--judges <n>] [--adapter <name>] [--budget <duration>]`
    ReviewRun,
    /// `land open <path> <run-id>`
    LandOpen,
    /// `land record <path> <run-id>`
    LandRecord,
    /// `loop run <path> <operator> [--max-runs <n>] [--spec <id>]...
    /// [--delegation <id>]`
    LoopRun,
    /// `run answer <path> <run-id> <question-id> <allow|deny> <operator> <reason...> [--note <text>]`
    RunAnswer,
    /// `run export (--trajectory | --attestation) <path> <run-id> --attempt <n> --out <file> [--include-unaccepted] [--name-repository]`
    RunExport,
    /// `spec return <path> <spec-id> <operator> <reason...> --expect-digest <sha256> --finding <finding>...`
    SpecReturn,
    /// `spec ratify <path> <spec-id> --head <commit> [--expect-digest <sha256>] [--act <file>] <operator> <reason...>`
    SpecRatify,
    /// `land ratify <path> <spec-id>`
    LandRatify,
    /// `record events <path> [--after <position>:<record-hash>] [--limit <n>]`
    RecordEvents,
    /// `version`, also spelled `--version` as the first argument
    Version,
    /// `--help`, optionally with a group or a verb as its topic.
    ///
    /// Not part of the command tree: [`Verb::all`] lists the operations, and a
    /// help request is not one. It is a verb here only so one dispatch handles
    /// every invocation.
    Help,
}

impl Verb {
    /// The stable dotted name the `--json` envelope carries as `verb` (spec 007
    /// section 3.1): the spelling with its words joined by `.`, as spec-spine
    /// names `index.check`. Help is `help`.
    pub fn dotted(self) -> String {
        match self {
            Verb::Help => "help".to_string(),
            v => v.spelling().replace(' ', "."),
        }
    }

    /// How the verb is written on a command line.
    pub fn spelling(self) -> &'static str {
        match self {
            Verb::ReviewStatus => "review status",
            Verb::LandWait => "land wait",
            Verb::LandArm => "land arm",
            Verb::LandPush => "land push",
            Verb::LandRestack => "land restack",
            Verb::LandStatus => "land status",
            Verb::LandCancelSuperseded => "land cancel-superseded",
            Verb::RunLease => "run lease",
            Verb::RunOp => "run op",
            Verb::RunEvents => "run events",
            Verb::Halt => "halt",
            Verb::Resume => "resume",
            Verb::ProjectRegister => "project register",
            Verb::ProjectList => "project list",
            Verb::ProjectSpecs => "project specs",
            Verb::ProjectArm => "project arm",
            Verb::ProjectDisarm => "project disarm",
            Verb::EnvPlan => "env plan",
            Verb::EnvApply => "env apply",
            Verb::EnvUpgrade => "env upgrade",
            Verb::EnvRemove => "env remove",
            Verb::Doctor => "doctor",
            Verb::WorkList => "work list",
            Verb::WorkShow => "work show",
            Verb::Run => "run",
            Verb::RunList => "run list",
            Verb::RunSupervision => "run supervision",
            Verb::RunShow => "run show",
            Verb::RunReport => "run report",
            Verb::Accept => "accept",
            Verb::HomeShow => "home show",
            Verb::HomePlan => "home plan",
            Verb::HomeApply => "home apply",
            Verb::InitPlan => "init plan",
            Verb::InitApply => "init apply",
            Verb::MigratePlan => "migrate plan",
            Verb::MigrateApply => "migrate apply",
            Verb::ProjectEnroll => "project enroll",
            Verb::ProjectUnenroll => "project unenroll",
            Verb::ConfigShow => "config show",
            Verb::ApprovalGrant => "approval grant",
            Verb::ApprovalShow => "approval show",
            Verb::HarnessShow => "harness show",
            Verb::HarnessUpgrade => "harness upgrade",
            Verb::SessionPayload => "session payload",
            Verb::StartupRecord => "startup record",
            Verb::StartupCapture => "startup capture",
            Verb::StartupQualify => "startup qualify",
            Verb::StartupShow => "startup show",
            Verb::StartupTrial => "startup trial",
            Verb::OverrideGrant => "override grant",
            Verb::OverrideRevoke => "override revoke",
            Verb::OverrideShow => "override show",
            Verb::OverrideRecover => "override recover",
            Verb::RunReconcile => "run reconcile",
            Verb::TransferPlan => "transfer plan",
            Verb::TransferApply => "transfer apply",
            Verb::TransferRevert => "transfer revert",
            Verb::TrustRootGenerate => "trust root-generate",
            Verb::TrustIssuerSign => "trust issuer-sign",
            Verb::TrustIssuerVerify => "trust issuer-verify",
            Verb::HostKeyInit => "host key init",
            Verb::HostKeyShow => "host key show",
            Verb::HostKeyRequest => "host key request",
            Verb::HostKeyRotate => "host key rotate",
            Verb::HostKeyVerify => "host key verify",
            Verb::HostCommitKeyInit => "host commit-key init",
            Verb::HostCommitKeyShow => "host commit-key show",
            Verb::HostCommitKeyRequest => "host commit-key request",
            Verb::DelegateIdentityInit => "delegate identity init",
            Verb::DelegateIdentityShow => "delegate identity show",
            Verb::DelegateIdentityRemove => "delegate identity remove",
            Verb::HostLogin => "host login",
            Verb::HostLogout => "host logout",
            Verb::HostStatus => "host status",
            Verb::HostNotify => "host notify",
            Verb::HostRun => "host run",
            Verb::HostServiceEnable => "host service enable",
            Verb::HostServiceStatus => "host service status",
            Verb::HostServiceDisable => "host service disable",
            Verb::PaneStart => "pane start",
            Verb::PaneList => "pane list",
            Verb::PaneAttach => "pane attach",
            Verb::PaneShow => "pane show",
            Verb::PaneStop => "pane stop",
            Verb::ProviderAccountAdd => "provider account add",
            Verb::ProviderAccountList => "provider account list",
            Verb::ProviderAccountSet => "provider account set",
            Verb::ProviderAccountRemove => "provider account remove",
            Verb::ProviderPoolRule => "provider pool rule",
            Verb::ProviderTokenSet => "provider token set",
            Verb::ProviderTokenClear => "provider token clear",
            Verb::ProviderTokenShow => "provider token show",
            Verb::ProviderCompare => "provider compare",
            Verb::ProviderCapture => "provider capture",
            Verb::ProviderQualify => "provider qualify",
            Verb::HostedLogin => "hosted login",
            Verb::HostedLogout => "hosted logout",
            Verb::HostedSubmit => "hosted submit",
            Verb::HostedSubmitRecords => "hosted submit-records",
            Verb::HostedDecision => "hosted decision",
            Verb::EventsLogin => "events login",
            Verb::EventsLogout => "events logout",
            Verb::EventsShow => "events show",
            Verb::Observe => "observe",
            Verb::ObserveShow => "observe show",
            Verb::ProposalList => "proposal list",
            Verb::ProposalShow => "proposal show",
            Verb::ProposalDismiss => "proposal dismiss",
            Verb::ProposalAcknowledge => "proposal acknowledge",
            Verb::ProposalAdmit => "proposal admit",
            Verb::ActVerify => "act verify",
            Verb::AdmissionDryRun => "admission dry-run",
            Verb::InputNote => "input note",
            Verb::InputCommand => "input command",
            Verb::ReviewShow => "review show",
            Verb::ReviewList => "review list",
            Verb::ReviewDecide => "review decide",
            Verb::ReviewLand => "review land",
            Verb::ReviewHold => "review hold",
            Verb::LoopShow => "loop show",
            Verb::ReviewRun => "review run",
            Verb::LandOpen => "land open",
            Verb::LandRecord => "land record",
            Verb::LoopRun => "loop run",
            Verb::RunAnswer => "run answer",
            Verb::RunExport => "run export",
            Verb::SpecReturn => "spec return",
            Verb::SpecRatify => "spec ratify",
            Verb::LandRatify => "land ratify",
            Verb::RecordEvents => "record events",
            Verb::Version => "version",
            Verb::Help => "--help",
        }
    }

    /// Which spec owns the behavior behind it.
    ///
    /// Spec 006's edges added the verbs 003, 004 and 005 name, so this is no
    /// longer one answer. Spec 006 section 3.1's table is where the mapping
    /// lives; this is that table, in code.
    pub fn owning_spec(self) -> &'static str {
        match self {
            Verb::ProjectRegister
            | Verb::ProjectList
            | Verb::ProjectArm
            | Verb::ProjectDisarm
            | Verb::EnvPlan
            | Verb::EnvApply
            | Verb::EnvUpgrade
            | Verb::EnvRemove
            | Verb::Doctor => "002-environment-lifecycle",
            Verb::ProjectSpecs => "192-corpus-at-head",
            Verb::WorkList | Verb::WorkShow | Verb::RunList => "003-work-and-run-semantics",
            // Spec 164 section 3.8: spec 006's command tree gains the row
            // `run report`, "owned by `003`", whose run records it folds. The
            // fold is 003's crate, reached through spec 164's additive edge.
            Verb::RunReport => "003-work-and-run-semantics",
            // Spec 006 section 3.11.5: the readiness override of 003 section
            // 3.1.4, in 003's crate.
            // Section 3.11.6: the reconciliation of 003 section 3.6.1.
            Verb::OverrideGrant
            | Verb::OverrideRevoke
            | Verb::OverrideShow
            // Section 3.11.8: the recovery of 003 section 3.1.5.
            | Verb::OverrideRecover
            | Verb::RunReconcile => "003-work-and-run-semantics",
            // `run` is 003's semantics through 004's adapter, and 006 section
            // 3.1 names both. The record and the outcome are 003's, so that is
            // the owner; the adapter is how the attempt happens.
            Verb::Run => "003-work-and-run-semantics",
            Verb::RunShow | Verb::Accept => "005-acceptance-and-evidence",
            // The managed-environment verbs. The behavior behind each is in
            // that spec's
            // crate, and the binding reaches it through one `extends` edge on
            // the crate 006 owns, which is how 006 section 3.1 admits a verb.
            Verb::HomeShow
            | Verb::HomePlan
            | Verb::HomeApply
            | Verb::InitPlan
            | Verb::InitApply
            | Verb::MigratePlan
            | Verb::MigrateApply
            | Verb::ProjectEnroll
            | Verb::ProjectUnenroll
            | Verb::ConfigShow
            | Verb::ApprovalGrant
            | Verb::ApprovalShow
            // Spec 006 section 3.11.1: the five verbs 002 sections 3.25 to
            // 3.29 need. Same crate, same boundary, same edge.
            | Verb::HarnessShow
            | Verb::HarnessUpgrade
            | Verb::SessionPayload
            | Verb::StartupRecord
            // Spec 006 section 3.11.2: the launch that binds a control to its
            // settings.
            | Verb::StartupCapture
            | Verb::StartupQualify
            | Verb::StartupShow
            // Spec 006 section 3.11.4: the managed-startup trial of 002
            // section 3.33.
            | Verb::StartupTrial
            // Spec 006 section 3.11.7: per-path ownership transfer, 002
            // section 3.35, in the environment crate.
            | Verb::TransferPlan
            | Verb::TransferApply
            | Verb::TransferRevert => "002-environment-lifecycle",
            // Spec 036: the offline issuer verbs. The formats and verifier are
            // the envelope crate's (spec 035); custody, entropy and
            // confirmation are this crate's own.
            Verb::TrustRootGenerate | Verb::TrustIssuerSign | Verb::TrustIssuerVerify => {
                "006-command-surface"
            }
            // Spec 127 sections 3.2, 3.5 and 3.6: the host key's custody and
            // its verbs, reached through 127's edge on this crate.
            Verb::HostKeyInit
            | Verb::HostKeyShow
            | Verb::HostKeyRequest
            | Verb::HostKeyRotate
            | Verb::HostKeyVerify => "127-host-signing-key",
            // Spec 150 section 3.3: the commit-signing key's custody and its
            // verbs, reached through 150's edge on this crate.
            Verb::DelegateIdentityInit
            | Verb::DelegateIdentityShow
            | Verb::DelegateIdentityRemove => "224-the-program-that-decides",
            Verb::HostCommitKeyInit | Verb::HostCommitKeyShow | Verb::HostCommitKeyRequest => {
                "150-host-request-and-commit-key"
            }
            // Spec 121 section 3.2: the host's hub login, reached through
            // 121's edge on this crate.
            Verb::HostLogin | Verb::HostLogout | Verb::HostStatus | Verb::HostRun => {
                "121-host-mode-and-hub-login"
            },
            // Spec 181 section 3.1: the host's push mode, reached through 181's
            // edge on this crate.
            Verb::HostNotify => "181-host-reports-push-mode",
            // Spec 175 section 3.4: the worker as the person's own service,
            // reached through 175's edge on this crate.
            Verb::HostServiceEnable | Verb::HostServiceStatus | Verb::HostServiceDisable => {
                "175-distribution-and-host-service"
            }
            // Spec 194 sections 3.2 and 3.3, reached through its edge on this
            // crate.
            Verb::PaneStart
            | Verb::PaneList
            | Verb::PaneAttach
            | Verb::PaneShow
            | Verb::PaneStop => "194-interactive-panes",
            // Spec 168 section 3.8: "Spec 006 section 3.1 gains five rows
            // owned by `002`". The account store is the home crate's, spec
            // 002's, and 168 reaches it through its edge on that crate.
            Verb::ProviderAccountAdd
            | Verb::ProviderAccountList
            | Verb::ProviderAccountSet
            | Verb::ProviderAccountRemove
            | Verb::ProviderPoolRule => "002-environment-lifecycle",
            // Spec 042 section 3.2: the provider token's custody, in the
            // home crate, reached through 042's edge on this crate.
            Verb::ProviderTokenSet | Verb::ProviderTokenClear | Verb::ProviderTokenShow => {
                "042-per-run-provider-configuration"
            }
            // Spec 052 sections 3.4 and 3.5: the golden comparison and the
            // capture, in the adapter's crate, reached through 052's edge on
            // this crate.
            Verb::ProviderCompare | Verb::ProviderCapture => "052-provider-golden-captures",
            // Spec 091: the qualification record's one writer, binding the
            // adapter's append to a verb.
            Verb::ProviderQualify => "091-provider-qualify",
            // Spec 038: the hosted client, amending 006; HTTP and custody in
            // its own crate, the bundle reader in the envelope crate.
            Verb::HostedLogin | Verb::HostedLogout | Verb::HostedSubmit | Verb::HostedDecision => {
                "038-hosted-client"
            }
            // Spec 123: run-record submission, amending 038.
            Verb::HostedSubmitRecords => "123-run-record-submission",
            Verb::EventsLogin | Verb::EventsLogout | Verb::EventsShow => "182-session-events",
            // Spec 027 section 3.9: observation and proposals, in its own
            // crate, reached through 027's edge on this crate.
            Verb::Observe
            | Verb::ObserveShow
            | Verb::ProposalList
            | Verb::ProposalShow
            | Verb::ProposalDismiss
            | Verb::ProposalAcknowledge
            | Verb::ProposalAdmit => "027-observation-and-proposals",
            Verb::ReviewStatus => "062-review-verdict-status",
            Verb::LandWait | Verb::LandArm | Verb::LandPush | Verb::LandRestack | Verb::LandStatus | Verb::LandCancelSuperseded => "063-land-verbs",
            Verb::RunLease | Verb::RunOp | Verb::RunEvents => "048-run-operations",
            Verb::Halt | Verb::Resume => "050-local-halt",
            // Spec 172: whether an act the cell recorded admits a reason
            // ci-gate needs the owner for. The check is the envelope crate's
            // and the verb writes nothing.
            Verb::ActVerify => "172-signed-act-verification",
            // Spec 049: the admission dry-run, amending 006; the evaluator and
            // the bundle reading are the envelope crate's, the verb writes
            // nothing.
            Verb::AdmissionDryRun => "049-admission-dry-run",
            // Spec 053: operator input, recorded in the run crate and placed
            // by the home crate, reached through 053's edge on this crate.
            Verb::InputNote | Verb::InputCommand => "053-operator-input-record",
            // Spec 082: the local review of an accepted candidate. The rule
            // is the review crate's and the records are the run crate's.
            Verb::ReviewShow
            | Verb::ReviewDecide
            | Verb::ReviewLand
            | Verb::ReviewHold
            | Verb::ReviewRun
            | Verb::LandOpen
            | Verb::LandRecord => "082-judges-and-decision",
            // Spec 083: the fold of the loop records, which are the run
            // crate's, and `loop run`, which sequences other verbs and decides
            // nothing.
            Verb::LoopShow | Verb::LoopRun => "083-loop-driver",
            // Spec 080 section 3.5: an operator's answer to a held call. The
            // records are the run crate's and the exchange the home crate's,
            // reached through 080's edge on this crate.
            Verb::RunAnswer => "080-work-order-and-questions",
            // Spec 102: one attempt as an ATIF trajectory, read from the
            // run crate's records and the home crate's retained stream.
            Verb::RunExport => "102-accepted-runs-as-agent-trajectories",
            // Spec 131: a draft returned with findings bound to its bytes.
            Verb::SpecReturn => "131-spec-return",
            // Spec 130: the owner's ratification of a draft's bytes, recorded
            // in the run crate's record, and its delivery as one commit, one
            // branch and one pull request through the land crate's effects.
            Verb::SpecRatify | Verb::LandRatify => "130-ratify-verb",
            // Spec 125: the reads the Desk lacks. The fold is the run crate's
            // and the verb writes nothing.
            Verb::RecordEvents | Verb::ReviewList | Verb::RunSupervision => "125-desk-aggregate-reads",
            // Spec 211: what the build fixed, and nothing read.
            Verb::Version => "211-version-answer",
            Verb::Help => "006-command-surface",
        }
    }

    /// Every operation, in the order the help text lists them.
    ///
    /// [`Verb::Help`] is deliberately absent: it is not an operation, and a
    /// usage error listing it would offer help as a thing to do.
    pub fn all() -> [Verb; Verb::Help as usize] {
        [
            Verb::ProjectRegister,
            Verb::ProjectList,
            Verb::ProjectSpecs,
            Verb::ProjectArm,
            Verb::ProjectDisarm,
            Verb::EnvPlan,
            Verb::EnvApply,
            Verb::EnvUpgrade,
            Verb::EnvRemove,
            Verb::Doctor,
            Verb::WorkList,
            Verb::WorkShow,
            Verb::Run,
            Verb::RunList,
            Verb::RunSupervision,
            Verb::RunShow,
            Verb::RunReport,
            Verb::Accept,
            Verb::HomeShow,
            Verb::HomePlan,
            Verb::HomeApply,
            Verb::InitPlan,
            Verb::InitApply,
            Verb::MigratePlan,
            Verb::MigrateApply,
            Verb::ProjectEnroll,
            Verb::ProjectUnenroll,
            Verb::ConfigShow,
            Verb::ApprovalGrant,
            Verb::ApprovalShow,
            Verb::HarnessShow,
            Verb::HarnessUpgrade,
            Verb::SessionPayload,
            Verb::StartupRecord,
            Verb::StartupCapture,
            Verb::StartupQualify,
            Verb::StartupShow,
            Verb::StartupTrial,
            Verb::OverrideGrant,
            Verb::OverrideRevoke,
            Verb::OverrideShow,
            Verb::OverrideRecover,
            Verb::RunReconcile,
            Verb::TransferPlan,
            Verb::TransferApply,
            Verb::TransferRevert,
            Verb::TrustRootGenerate,
            Verb::TrustIssuerSign,
            Verb::TrustIssuerVerify,
            Verb::HostKeyInit,
            Verb::HostKeyShow,
            Verb::HostKeyRequest,
            Verb::HostKeyRotate,
            Verb::HostKeyVerify,
            Verb::HostCommitKeyInit,
            Verb::HostCommitKeyShow,
            Verb::HostCommitKeyRequest,
            Verb::DelegateIdentityInit,
            Verb::DelegateIdentityShow,
            Verb::DelegateIdentityRemove,
            Verb::HostLogin,
            Verb::HostLogout,
            Verb::HostStatus,
            Verb::HostNotify,
            Verb::HostRun,
            Verb::HostServiceEnable,
            Verb::HostServiceStatus,
            Verb::HostServiceDisable,
            Verb::PaneStart,
            Verb::PaneList,
            Verb::PaneAttach,
            Verb::PaneShow,
            Verb::PaneStop,
            Verb::ProviderAccountAdd,
            Verb::ProviderAccountList,
            Verb::ProviderAccountSet,
            Verb::ProviderAccountRemove,
            Verb::ProviderPoolRule,
            Verb::ProviderTokenSet,
            Verb::ProviderTokenClear,
            Verb::ProviderTokenShow,
            Verb::ProviderCompare,
            Verb::ProviderCapture,
            Verb::ProviderQualify,
            Verb::HostedLogin,
            Verb::HostedLogout,
            Verb::HostedSubmit,
            Verb::HostedSubmitRecords,
            Verb::HostedDecision,
            Verb::EventsLogin,
            Verb::EventsLogout,
            Verb::EventsShow,
            Verb::Observe,
            Verb::ObserveShow,
            Verb::ProposalList,
            Verb::ProposalShow,
            Verb::ProposalDismiss,
            Verb::ProposalAcknowledge,
            Verb::ProposalAdmit,
            Verb::ReviewStatus,
            Verb::LandWait,
            Verb::LandArm,
            Verb::LandPush,
            Verb::LandRestack,
            Verb::LandStatus,
            Verb::LandCancelSuperseded,
            Verb::RunLease,
            Verb::RunOp,
            Verb::RunEvents,
            Verb::Halt,
            Verb::Resume,
            Verb::ActVerify,
            Verb::AdmissionDryRun,
            Verb::InputNote,
            Verb::InputCommand,
            Verb::ReviewShow,
            Verb::ReviewList,
            Verb::ReviewDecide,
            Verb::ReviewLand,
            Verb::ReviewHold,
            Verb::LoopShow,
            Verb::ReviewRun,
            Verb::LandOpen,
            Verb::LandRecord,
            Verb::LoopRun,
            Verb::RunAnswer,
            Verb::RunExport,
            Verb::SpecReturn,
            Verb::SpecRatify,
            Verb::LandRatify,
            Verb::RecordEvents,
            Verb::Version,
        ]
    }

    /// The groups a help topic may name.
    pub const GROUPS: [&'static str; 34] = [
        "project",
        "env",
        "work",
        "run",
        "accept",
        "home",
        "init",
        "migrate",
        "config",
        "approval",
        "harness",
        "session",
        "startup",
        "override",
        "transfer",
        "trust",
        "host",
        "delegate",
        "provider",
        "hosted",
        "events",
        "observe",
        "proposal",
        "review",
        "land",
        "halt",
        "resume",
        "act",
        "admission",
        "input",
        "loop",
        "spec",
        "record",
        "version",
    ];

    /// Parse a verb from the leading arguments, returning how many it consumed.
    pub fn parse(args: &[String]) -> Option<(Verb, usize)> {
        let first = args.first()?.as_str();
        let second = args.get(1).map(String::as_str);
        match (first, second) {
            ("land", Some("wait")) => Some((Verb::LandWait, 2)),
            ("land", Some("arm")) => Some((Verb::LandArm, 2)),
            ("land", Some("push")) => Some((Verb::LandPush, 2)),
            ("land", Some("cancel-superseded")) => Some((Verb::LandCancelSuperseded, 2)),
            ("land", Some("status")) => Some((Verb::LandStatus, 2)),
            ("land", Some("restack")) => Some((Verb::LandRestack, 2)),
            ("land", Some("open")) => Some((Verb::LandOpen, 2)),
            ("land", Some("record")) => Some((Verb::LandRecord, 2)),
            ("land", Some("ratify")) => Some((Verb::LandRatify, 2)),
            ("review", Some("status")) => Some((Verb::ReviewStatus, 2)),
            ("review", Some("show")) => Some((Verb::ReviewShow, 2)),
            ("review", Some("list")) => Some((Verb::ReviewList, 2)),
            ("review", Some("decide")) => Some((Verb::ReviewDecide, 2)),
            ("review", Some("land")) => Some((Verb::ReviewLand, 2)),
            ("review", Some("hold")) => Some((Verb::ReviewHold, 2)),
            ("loop", Some("show")) => Some((Verb::LoopShow, 2)),
            ("loop", Some("run")) => Some((Verb::LoopRun, 2)),
            ("review", Some("run")) => Some((Verb::ReviewRun, 2)),
            ("act", Some("verify")) => Some((Verb::ActVerify, 2)),
            ("admission", Some("dry-run")) => Some((Verb::AdmissionDryRun, 2)),
            ("input", Some("note")) => Some((Verb::InputNote, 2)),
            ("input", Some("command")) => Some((Verb::InputCommand, 2)),
            ("project", Some("register")) => Some((Verb::ProjectRegister, 2)),
            ("project", Some("list")) => Some((Verb::ProjectList, 2)),
            ("project", Some("specs")) => Some((Verb::ProjectSpecs, 2)),
            ("project", Some("arm")) => Some((Verb::ProjectArm, 2)),
            ("project", Some("enroll")) => Some((Verb::ProjectEnroll, 2)),
            ("project", Some("unenroll")) => Some((Verb::ProjectUnenroll, 2)),
            ("project", Some("disarm")) => Some((Verb::ProjectDisarm, 2)),
            ("env", Some("plan")) => Some((Verb::EnvPlan, 2)),
            ("env", Some("apply")) => Some((Verb::EnvApply, 2)),
            ("env", Some("upgrade")) => Some((Verb::EnvUpgrade, 2)),
            ("env", Some("remove")) => Some((Verb::EnvRemove, 2)),
            ("doctor", _) => Some((Verb::Doctor, 1)),
            // Spec 211 section 3.1: the option is taken here only, as the
            // first argument; after a verb it is that verb's.
            ("version" | "--version", _) => Some((Verb::Version, 1)),
            // Spec 050: one-word verbs, as `doctor` is.
            ("halt", _) => Some((Verb::Halt, 1)),
            ("resume", _) => Some((Verb::Resume, 1)),
            ("work", Some("list")) => Some((Verb::WorkList, 2)),
            ("work", Some("show")) => Some((Verb::WorkShow, 2)),
            // `list`, `show` and `reconcile` are reserved after `run`, so a run id may not
            // be spelled either of them. Stated here rather than discovered:
            // the alternative is an id that silently becomes a subcommand.
            // Spec 048 reserves `lease`, `op` and `events` the same way, and
            // spec 080 reserves `answer`.
            ("run", Some("list")) => Some((Verb::RunList, 2)),
            ("run", Some("supervision")) => Some((Verb::RunSupervision, 2)),
            ("run", Some("lease")) => Some((Verb::RunLease, 2)),
            ("run", Some("op")) => Some((Verb::RunOp, 2)),
            ("run", Some("events")) => Some((Verb::RunEvents, 2)),
            ("run", Some("answer")) => Some((Verb::RunAnswer, 2)),
            ("run", Some("report")) => Some((Verb::RunReport, 2)),
            ("run", Some("export")) => Some((Verb::RunExport, 2)),
            ("spec", Some("return")) => Some((Verb::SpecReturn, 2)),
            ("spec", Some("ratify")) => Some((Verb::SpecRatify, 2)),
            ("record", Some("events")) => Some((Verb::RecordEvents, 2)),
            ("run", Some("show")) => Some((Verb::RunShow, 2)),
            ("run", Some("reconcile")) => Some((Verb::RunReconcile, 2)),
            ("run", _) => Some((Verb::Run, 1)),
            ("accept", _) => Some((Verb::Accept, 1)),
            ("home", Some("show")) => Some((Verb::HomeShow, 2)),
            ("home", Some("plan")) => Some((Verb::HomePlan, 2)),
            ("home", Some("apply")) => Some((Verb::HomeApply, 2)),
            ("init", Some("plan")) => Some((Verb::InitPlan, 2)),
            ("init", Some("apply")) => Some((Verb::InitApply, 2)),
            ("migrate", Some("plan")) => Some((Verb::MigratePlan, 2)),
            ("migrate", Some("apply")) => Some((Verb::MigrateApply, 2)),
            ("config", Some("show")) => Some((Verb::ConfigShow, 2)),
            ("approval", Some("grant")) => Some((Verb::ApprovalGrant, 2)),
            ("approval", Some("show")) => Some((Verb::ApprovalShow, 2)),
            ("harness", Some("show")) => Some((Verb::HarnessShow, 2)),
            ("harness", Some("upgrade")) => Some((Verb::HarnessUpgrade, 2)),
            ("session", Some("payload")) => Some((Verb::SessionPayload, 2)),
            ("startup", Some("record")) => Some((Verb::StartupRecord, 2)),
            ("startup", Some("capture")) => Some((Verb::StartupCapture, 2)),
            ("startup", Some("qualify")) => Some((Verb::StartupQualify, 2)),
            ("startup", Some("show")) => Some((Verb::StartupShow, 2)),
            ("startup", Some("trial")) => Some((Verb::StartupTrial, 2)),
            ("override", Some("grant")) => Some((Verb::OverrideGrant, 2)),
            ("override", Some("revoke")) => Some((Verb::OverrideRevoke, 2)),
            ("override", Some("show")) => Some((Verb::OverrideShow, 2)),
            ("override", Some("recover")) => Some((Verb::OverrideRecover, 2)),
            ("transfer", Some("plan")) => Some((Verb::TransferPlan, 2)),
            ("transfer", Some("apply")) => Some((Verb::TransferApply, 2)),
            ("transfer", Some("revert")) => Some((Verb::TransferRevert, 2)),
            ("trust", Some("root-generate")) => Some((Verb::TrustRootGenerate, 2)),
            ("trust", Some("issuer-sign")) => Some((Verb::TrustIssuerSign, 2)),
            ("trust", Some("issuer-verify")) => Some((Verb::TrustIssuerVerify, 2)),
            ("hosted", Some("login")) => Some((Verb::HostedLogin, 2)),
            ("hosted", Some("logout")) => Some((Verb::HostedLogout, 2)),
            ("hosted", Some("submit")) => Some((Verb::HostedSubmit, 2)),
            ("hosted", Some("submit-records")) => Some((Verb::HostedSubmitRecords, 2)),
            ("hosted", Some("decision")) => Some((Verb::HostedDecision, 2)),
            ("events", Some("login")) => Some((Verb::EventsLogin, 2)),
            ("events", Some("logout")) => Some((Verb::EventsLogout, 2)),
            ("events", Some("show")) => Some((Verb::EventsShow, 2)),
            // `show` is reserved after `observe`, as `list` is after `run`.
            ("observe", Some("show")) => Some((Verb::ObserveShow, 2)),
            ("observe", _) => Some((Verb::Observe, 1)),
            ("proposal", Some("list")) => Some((Verb::ProposalList, 2)),
            ("proposal", Some("show")) => Some((Verb::ProposalShow, 2)),
            ("proposal", Some("dismiss")) => Some((Verb::ProposalDismiss, 2)),
            ("proposal", Some("acknowledge")) => Some((Verb::ProposalAcknowledge, 2)),
            ("proposal", Some("admit")) => Some((Verb::ProposalAdmit, 2)),
            ("provider", Some("compare")) => Some((Verb::ProviderCompare, 2)),
            ("provider", Some("capture")) => Some((Verb::ProviderCapture, 2)),
            ("provider", Some("qualify")) => Some((Verb::ProviderQualify, 2)),
            // `host key <act>` (spec 127), three words as `provider token` is.
            ("host", Some("key")) => match args.get(2).map(String::as_str) {
                Some("init") => Some((Verb::HostKeyInit, 3)),
                Some("show") => Some((Verb::HostKeyShow, 3)),
                Some("request") => Some((Verb::HostKeyRequest, 3)),
                Some("rotate") => Some((Verb::HostKeyRotate, 3)),
                Some("verify") => Some((Verb::HostKeyVerify, 3)),
                _ => None,
            },
            // `delegate identity <act>` (spec 224).
            ("delegate", Some("identity")) => match args.get(2).map(String::as_str) {
                Some("init") => Some((Verb::DelegateIdentityInit, 3)),
                Some("show") => Some((Verb::DelegateIdentityShow, 3)),
                Some("remove") => Some((Verb::DelegateIdentityRemove, 3)),
                _ => None,
            },
            // `host commit-key <act>` (spec 150).
            ("host", Some("commit-key")) => match args.get(2).map(String::as_str) {
                Some("init") => Some((Verb::HostCommitKeyInit, 3)),
                Some("show") => Some((Verb::HostCommitKeyShow, 3)),
                Some("request") => Some((Verb::HostCommitKeyRequest, 3)),
                _ => None,
            },
            // `host login`, `host logout`, `host status` (spec 121).
            ("host", Some("login")) => Some((Verb::HostLogin, 2)),
            ("host", Some("logout")) => Some((Verb::HostLogout, 2)),
            ("host", Some("status")) => Some((Verb::HostStatus, 2)),
            ("host", Some("notify")) => Some((Verb::HostNotify, 2)),
            ("host", Some("run")) => Some((Verb::HostRun, 2)),
            // `host service <act>` (spec 175).
            ("host", Some("service")) => match args.get(2).map(String::as_str) {
                Some("enable") => Some((Verb::HostServiceEnable, 3)),
                Some("status") => Some((Verb::HostServiceStatus, 3)),
                Some("disable") => Some((Verb::HostServiceDisable, 3)),
                _ => None,
            },
            ("pane", Some("start")) => Some((Verb::PaneStart, 2)),
            ("pane", Some("list")) => Some((Verb::PaneList, 2)),
            ("pane", Some("attach")) => Some((Verb::PaneAttach, 2)),
            ("pane", Some("show")) => Some((Verb::PaneShow, 2)),
            ("pane", Some("stop")) => Some((Verb::PaneStop, 2)),
            // The first three-word group: `provider token <act>` (spec 042).
            ("provider", Some("account")) => match args.get(2).map(String::as_str) {
                Some("add") => Some((Verb::ProviderAccountAdd, 3)),
                Some("list") => Some((Verb::ProviderAccountList, 3)),
                Some("set") => Some((Verb::ProviderAccountSet, 3)),
                Some("remove") => Some((Verb::ProviderAccountRemove, 3)),
                _ => None,
            },
            ("provider", Some("pool")) => match args.get(2).map(String::as_str) {
                Some("rule") => Some((Verb::ProviderPoolRule, 3)),
                _ => None,
            },
            ("provider", Some("token")) => match args.get(2).map(String::as_str) {
                Some("set") => Some((Verb::ProviderTokenSet, 3)),
                Some("clear") => Some((Verb::ProviderTokenClear, 3)),
                Some("show") => Some((Verb::ProviderTokenShow, 3)),
                _ => None,
            },
            _ => None,
        }
    }
}

/// The stable name for a command line that did not resolve to a verb.
///
/// A known group and its following word name a two-word attempted verb. An
/// unknown first word stands alone, so a following path or operand cannot be
/// mistaken for part of the operation name.
pub fn usage_verb(args: &[String]) -> String {
    let words: Vec<&str> = args
        .iter()
        .filter(|arg| !arg.starts_with('-'))
        .map(String::as_str)
        .collect();
    let Some(first) = words.first() else {
        return "unknown".to_string();
    };
    if Verb::GROUPS.contains(first)
        && let Some(second) = words.get(1)
        && operation_word(second)
    {
        return format!("{first}.{second}");
    }
    (*first).to_string()
}

/// Whether a token has the command tree's word shape rather than a path or
/// another operand's shape.
fn operation_word(word: &str) -> bool {
    word.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// What the caller asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// The verb.
    pub verb: Verb,
    /// Everything after it.
    pub rest: Vec<String>,
    /// Whether `--json` was given.
    pub json: bool,
    /// Whether this is a help request rather than an operation.
    pub help: bool,
}

/// Why the arguments do not name an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError {
    /// What the caller wrote.
    pub given: String,
    /// The verbs that exist.
    pub available: Vec<String>,
}

impl UsageError {
    /// A message that names the verb and lists the ones that exist.
    pub fn describe(&self) -> String {
        let mut out = if self.given.is_empty() {
            "no verb given\n".to_string()
        } else {
            format!("unknown verb `{}`\n", self.given)
        };
        out.push_str("available verbs:\n");
        for v in &self.available {
            out.push_str(&format!("  {v}\n"));
        }
        out
    }
}

/// Parse a command line.
///
/// `--json` is accepted anywhere after the verb, because an operator adding it
/// to a command they already typed should not have to move it.
pub fn parse(args: &[String]) -> Result<Invocation, UsageError> {
    let available: Vec<String> = Verb::all()
        .iter()
        .map(|v| v.spelling().to_string())
        .collect();

    // A help request is answered before a verb is resolved, because its topic
    // may be a GROUP (`work`, `run`) that is not a verb. `work --help` has to
    // work: it is the only thing that tells an operator which `work` verbs
    // exist, and a usage error would be the wrong answer to a right question.
    if args.iter().any(|a| a == "--help" || a == "-h") {
        let topic: Vec<String> = args
            .iter()
            .filter(|a| !a.starts_with('-'))
            .cloned()
            .collect();
        return Ok(Invocation {
            verb: Verb::Help,
            rest: topic,
            json: args.iter().any(|a| a == "--json"),
            help: true,
        });
    }

    match Verb::parse(args) {
        Some((verb, consumed)) => {
            let tail = &args[consumed..];
            Ok(Invocation {
                verb,
                rest: tail.iter().filter(|a| *a != "--json").cloned().collect(),
                json: tail.iter().any(|a| a == "--json"),
                help: false,
            })
        }
        None => Err(UsageError {
            given: args.join(" "),
            available,
        }),
    }
}

/// The help text for a topic: a group, a verb, or everything.
///
/// A rendering of [`Verb::all`] rather than a second list, so a verb that joins
/// the tree appears here without anyone remembering to add it.
pub fn help_text(topic: &[String]) -> String {
    let prefix = topic.first().map(String::as_str).unwrap_or("");
    let matching: Vec<Verb> = Verb::all()
        .into_iter()
        .filter(|v| prefix.is_empty() || v.spelling().split(' ').next() == Some(prefix))
        .collect();

    let mut out = String::new();
    if matching.is_empty() {
        out.push_str(&format!("no verbs match `{prefix}`\n"));
        out.push_str("groups:\n");
        for g in Verb::GROUPS {
            out.push_str(&format!("  {g}\n"));
        }
        return out;
    }
    out.push_str("verbs:\n");
    for v in matching {
        out.push_str(&format!("  {:<18} {}\n", v.spelling(), v.owning_spec()));
    }
    out.push_str(
        "\nMost verbs take a target path, and every verb accepts --json.\n\
         The `home` verbs read and write the product's own home and take no path.\n\
         `init plan` and `home plan` write nothing; the matching `apply` performs it.\n\
         `home apply` shows the settings modification and refuses it by default; it is\n\
         performed only by `--consent-settings <token>` naming the token the plan printed.\n\
         The token covers the content and the settings file it goes into, so a file that\n\
         changed since the plan is shown again rather than overwritten. `--remove-settings`\n\
         takes back only what this product can prove it placed.\n\
         Initialization stops after registering and qualifying: arming and running\n\
         are separate explicit acts.\n\
         The `trust` verbs are offline: every path is an explicit option, they read\n\
         no home or project, and `issuer-sign` signs only with `--confirm <digest>`.\n\
         `admission dry-run` evaluates a bundle under a policy from two files and\n\
         writes nothing; a refusal is its answer, exit 1, not a failure.\n\
         The `delegate identity` verbs keep the secret and the key of a machine that\n\
         is to decide for a person. The key decides nothing yet.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn every_verb_parses_from_its_own_spelling() {
        for (index, v) in Verb::all().into_iter().enumerate() {
            assert_eq!(v as usize, index, "Verb::all is incomplete or reordered");
            let parsed = parse(&argv(v.spelling()))
                .unwrap_or_else(|_| panic!("{} did not parse", v.spelling()));
            assert_eq!(parsed.verb, v);
        }
    }

    #[test]
    fn an_unknown_usage_name_never_absorbs_an_operand() {
        assert_eq!(
            usage_verb(&argv("frobnicate /tmp/project --json")),
            "frobnicate"
        );
        assert_eq!(
            usage_verb(&argv("env publish /tmp/project --json")),
            "env.publish"
        );
        assert_eq!(usage_verb(&argv("project /tmp/project --json")), "project");
        assert_eq!(usage_verb(&argv("project ./project --json")), "project");
        assert_eq!(usage_verb(&argv("project tmp/project --json")), "project");
        assert_eq!(usage_verb(&argv("--json")), "unknown");
    }

    #[test]
    fn an_unknown_verb_is_a_usage_error_that_names_it_and_lists_the_others() {
        let e = parse(&argv("env publish")).unwrap_err();
        let text = e.describe();
        assert!(text.contains("env publish"));
        assert!(text.contains("env apply"));
        assert!(text.contains("doctor"));
    }

    #[test]
    fn no_verb_at_all_is_a_usage_error_too() {
        let e = parse(&[]).unwrap_err();
        assert!(e.describe().contains("no verb given"));
    }

    #[test]
    fn json_is_accepted_after_the_verb_and_removed_from_the_rest() {
        let i = parse(&argv("project register /tmp/x --json")).unwrap();
        assert!(i.json);
        assert_eq!(i.rest, ["/tmp/x"]);
    }

    #[test]
    fn without_json_the_default_is_the_human_rendering() {
        assert!(!parse(&argv("doctor")).unwrap().json);
    }

    #[test]
    fn the_new_groups_have_a_preview_and_a_performance_spelled_the_same_way() {
        // `env plan` / `env apply` is the vocabulary this binary already has,
        // so `home` and `init` and `migrate` use it rather than inventing a
        // second spelling for the same distinction.
        for group in ["home", "init", "migrate"] {
            let plan = parse(&argv(&format!("{group} plan"))).unwrap();
            let apply = parse(&argv(&format!("{group} apply"))).unwrap();
            assert_ne!(plan.verb, apply.verb);
            assert!(plan.verb.spelling().ends_with("plan"));
            assert!(apply.verb.spelling().ends_with("apply"));
        }
    }

    #[test]
    fn every_group_names_at_least_one_verb_in_the_help() {
        for group in Verb::GROUPS {
            let text = help_text(&[group.to_string()]);
            assert!(
                !text.starts_with("no verbs match"),
                "the help has nothing for the group `{group}`"
            );
        }
    }

    #[test]
    fn a_reason_with_spaces_survives_parsing() {
        let i = parse(&argv("approval grant /p 003-x bart reviewed the diff")).unwrap();
        assert_eq!(i.verb, Verb::ApprovalGrant);
        assert_eq!(i.rest, ["/p", "003-x", "bart", "reviewed", "the", "diff"]);
    }

    #[test]
    fn there_is_no_verb_that_publishes() {
        for v in Verb::all() {
            assert!(!v.spelling().contains("publish"));
            assert!(!v.spelling().contains("release"));
        }
    }
}
