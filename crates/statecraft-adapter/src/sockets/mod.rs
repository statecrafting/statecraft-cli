//! The sockets an attempt's process group held, and who holds a port.
//!
//! Spec 096. Two narrow queries, copied from the MIT crate `listeners` 0.6.1
//! and narrowed as its section 3.5 says (`PROVENANCE.md` beside this file
//! names the upstream commit and lists every change):
//!
//! - [`census`]: the TCP and UDP sockets over IPv4 and IPv6 that the members
//!   of one process group hold, taken by the supervisor immediately before it
//!   signals the group (section 3.1). One pass, never retried, abandoned at
//!   [`DEADLINE`] (section 3.6).
//! - [`holders`]: the processes holding a TCP socket bound to one local port
//!   on a loopback or wildcard address, looked up when a bind to a named
//!   port has failed with the address in use (section 3.4). Never before the
//!   bind: a check before it would race it.
//!
//! A census is evidence. Nothing here decides an outcome, and a failure to
//! read is never "nothing found": it is an unread member or an `unavailable`
//! census (section 3.2).

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::Duration;

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos;

/// How long one census may take before it is abandoned and recorded
/// `unavailable` with the reason `deadline` (spec 096 section 3.6).
pub const DEADLINE: Duration = Duration::from_millis(500);

/// The fixed note `run show` renders beside a census (section 3.3): the
/// bound is spec 004's process group, and a descendant that left it is
/// outside the census exactly as it is outside the kill.
pub const MEMBERS_NOTE: &str = "only members of the attempt's process group are counted; a \
                                descendant that left the group with setsid or setpgid is not";

/// The reason a census abandoned at [`DEADLINE`] records.
pub const DEADLINE_REASON: &str = "deadline";

/// The reason an unread member that exited between the listing and the read
/// records. It does not make a census `partial` on its own.
pub const EXITED: &str = "exited";

/// Which path ended the group the census was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CensusPath {
    /// The leader ended by itself and the supervisor ended what it left.
    Completed,
    /// The deadline ended the group.
    Deadline,
    /// The caller's watch stopped the group, or refused its spawn.
    Stopped,
}

impl CensusPath {
    /// The word the record and `run show` use.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Deadline => "deadline",
            Self::Stopped => "stopped",
        }
    }
}

/// What a census established (spec 096 section 3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CensusState {
    /// Every member was read. An empty list says no member held a socket.
    Taken,
    /// At least one member could not be read; each is named.
    Partial,
    /// No census could be taken; the reason is recorded.
    Unavailable,
    /// The platform is neither macOS nor Linux.
    Unsupported,
}

impl CensusState {
    /// The word the record and `run show` use.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Taken => "taken",
            Self::Partial => "partial",
            Self::Unavailable => "unavailable",
            Self::Unsupported => "unsupported",
        }
    }
}

/// One socket a member held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CensusEntry {
    /// `tcp` or `udp`.
    pub protocol: String,
    /// IP and port, IPv4 or IPv6.
    pub local_address: String,
    /// The TCP state word; `unknown` for UDP, which has none.
    pub state: String,
    /// The member that holds the socket.
    pub pid: u32,
    /// The member's name as the platform reports it, lossily decoded.
    pub process_name: String,
}

/// A member whose sockets could not be read, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unread {
    /// The member.
    pub pid: u32,
    /// Why: [`EXITED`], or what the platform said.
    pub reason: String,
}

/// One census of one process group (spec 096 section 3.2).
///
/// `entries` is present exactly when the state is `taken` or `partial`, so an
/// empty list is never written for a census that was not taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Census {
    /// What the census established.
    pub state: CensusState,
    /// Why it is `unavailable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The platform, when it is `unsupported`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// The members that could not be read, by pid.
    #[serde(default)]
    pub unread: Vec<Unread>,
    /// What the readable members held, ordered by pid, protocol, local
    /// address and state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<CensusEntry>>,
    /// The process group.
    pub group: u32,
    /// The path that took it.
    pub path: CensusPath,
}

impl Census {
    /// A group found already gone: taken, with no members and no sockets,
    /// because the absence of a member was established (section 3.1).
    #[must_use]
    pub fn gone(group: u32, path: CensusPath) -> Self {
        Self {
            state: CensusState::Taken,
            reason: None,
            platform: None,
            unread: Vec::new(),
            entries: Some(Vec::new()),
            group,
            path,
        }
    }

    /// No census could be taken, for `reason`.
    #[must_use]
    pub fn unavailable(group: u32, path: CensusPath, reason: impl Into<String>) -> Self {
        Self {
            state: CensusState::Unavailable,
            reason: Some(reason.into()),
            platform: None,
            unread: Vec::new(),
            entries: None,
            group,
            path,
        }
    }

    /// The platform is neither macOS nor Linux.
    #[must_use]
    pub fn unsupported(group: u32, path: CensusPath) -> Self {
        Self {
            state: CensusState::Unsupported,
            reason: None,
            platform: Some(std::env::consts::OS.to_string()),
            unread: Vec::new(),
            entries: None,
            group,
            path,
        }
    }

    /// The lines `run show` renders for this census, without the attempt.
    #[must_use]
    pub fn describe(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.state != CensusState::Taken {
            let mut head = self.state.word().to_string();
            if let Some(reason) = &self.reason {
                head.push_str(&format!(": {reason}"));
            }
            if let Some(platform) = &self.platform {
                head.push_str(&format!(": {platform}"));
            }
            lines.push(head);
        }
        for u in &self.unread {
            lines.push(format!("pid {} not read: {}", u.pid, u.reason));
        }
        match &self.entries {
            Some(entries) if entries.is_empty() => lines.push("no socket held".to_string()),
            Some(entries) => {
                for e in entries {
                    lines.push(format!(
                        "{} {} {} pid {} ({})",
                        e.protocol, e.local_address, e.state, e.pid, e.process_name
                    ));
                }
            }
            None => {}
        }
        lines
    }
}

/// Take one census of `group`'s members, on the path that is ending it.
///
/// On macOS and Linux one pass over the members' descriptors, abandoned at
/// [`DEADLINE`]; elsewhere `unsupported`. Never fails: what could not be read
/// is in the census.
#[must_use]
pub fn census(group: u32, path: CensusPath) -> Census {
    #[cfg(target_os = "macos")]
    {
        take(macos::Darwin, group, path, DEADLINE)
    }
    #[cfg(target_os = "linux")]
    {
        take(linux::Proc::live(), group, path, DEADLINE)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Census::unsupported(group, path)
    }
}

/// A transport protocol, in the order entries are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    fn word(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }
}

/// One socket as a platform read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Socket {
    pub(crate) protocol: Protocol,
    pub(crate) local: SocketAddr,
    pub(crate) state: &'static str,
}

/// What reading one member came to.
#[derive(Debug)]
pub(crate) enum Read {
    /// Its TCP and UDP sockets over IP.
    Sockets(Vec<Socket>),
    /// It exited between the listing and the read.
    Exited,
    /// It could not be read, and why.
    Unread(String),
}

/// One platform's two reads. `read` answers `Err` when the socket tables
/// themselves could not be read, which makes the census `unavailable`.
pub(crate) trait Platform: Send + 'static {
    fn members(&self, group: u32) -> Result<Vec<u32>, String>;
    fn read(&self, pid: u32) -> Result<Read, String>;
    fn name(&self, pid: u32) -> String;
}

/// One census through `platform`, abandoned at `deadline`.
///
/// The pass runs on its own thread so the bound holds whatever the platform
/// does; a pass still running at the deadline is left to finish on its own
/// and its answer is discarded. It only reads.
pub(crate) fn take<P: Platform>(
    platform: P,
    group: u32,
    path: CensusPath,
    deadline: Duration,
) -> Census {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("socket-census".into())
        .spawn(move || {
            let _ = tx.send(pass(&platform, group, path));
        });
    if let Err(e) = spawned {
        return Census::unavailable(group, path, format!("the census could not start: {e}"));
    }
    rx.recv_timeout(deadline)
        .unwrap_or_else(|_| Census::unavailable(group, path, DEADLINE_REASON))
}

fn pass<P: Platform>(platform: &P, group: u32, path: CensusPath) -> Census {
    let members = match platform.members(group) {
        Ok(members) => members,
        Err(why) => {
            return Census::unavailable(group, path, format!("the member listing failed: {why}"));
        }
    };
    let mut held: Vec<(u32, Protocol, SocketAddr, &'static str, String)> = Vec::new();
    let mut unread = Vec::new();
    let mut partial = false;
    for pid in members {
        match platform.read(pid) {
            Ok(Read::Sockets(sockets)) => {
                if sockets.is_empty() {
                    continue;
                }
                let name = platform.name(pid);
                for s in sockets {
                    held.push((pid, s.protocol, s.local, s.state, name.clone()));
                }
            }
            Ok(Read::Exited) => unread.push(Unread {
                pid,
                reason: EXITED.to_string(),
            }),
            Ok(Read::Unread(reason)) => {
                partial = true;
                unread.push(Unread { pid, reason });
            }
            Err(why) => {
                return Census::unavailable(
                    group,
                    path,
                    format!("the socket tables could not be read: {why}"),
                );
            }
        }
    }
    held.sort();
    held.dedup();
    unread.sort_by_key(|u| u.pid);
    Census {
        state: if partial {
            CensusState::Partial
        } else {
            CensusState::Taken
        },
        reason: None,
        platform: None,
        unread,
        entries: Some(
            held.into_iter()
                .map(|(pid, protocol, local, state, name)| CensusEntry {
                    protocol: protocol.word().to_string(),
                    local_address: local.to_string(),
                    state: state.to_string(),
                    pid,
                    process_name: name,
                })
                .collect(),
        ),
        group,
        path,
    }
}

/// A process holding a port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Holder {
    /// The process.
    pub pid: u32,
    /// Its name, lossily decoded.
    pub process_name: String,
}

/// Who holds a local TCP port (spec 096 section 3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holders {
    /// Each process found holding a TCP socket bound to the port on a
    /// loopback or wildcard address, by pid.
    Found(Vec<Holder>),
    /// None was found among the processes this user can read: the holder
    /// may belong to another user.
    NotVisible,
    /// The tables could not be read, and why.
    Unavailable(String),
}

impl Holders {
    /// The refusal's text for `port`.
    #[must_use]
    pub fn describe(&self, port: u16) -> String {
        match self {
            Self::Found(holders) => format!(
                "port {port} is held by {}",
                holders
                    .iter()
                    .map(|h| format!("pid {} ({})", h.pid, h.process_name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::NotVisible => format!(
                "port {port} is in use and no holder was found: not-visible, the holder may \
                 belong to another user"
            ),
            Self::Unavailable(why) => {
                format!("port {port} is in use and no holder was found: unavailable, {why}")
            }
        }
    }
}

/// Whether `address` is one a holder of a local port may be bound to: a
/// loopback or wildcard address, IPv4-mapped included.
pub(crate) fn loopback_or_wildcard(address: &SocketAddr) -> bool {
    let ip = match address.ip() {
        std::net::IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map_or(std::net::IpAddr::V6(v6), std::net::IpAddr::V4),
        ip => ip,
    };
    ip.is_loopback() || ip.is_unspecified()
}

/// The processes holding a TCP socket bound to local `port` on a loopback or
/// wildcard address. The one whole-system scan, bounded to the processes
/// this user can read.
#[must_use]
pub fn holders(port: u16) -> Holders {
    #[cfg(target_os = "macos")]
    {
        macos::holders(port)
    }
    #[cfg(target_os = "linux")]
    {
        linux::Proc::live().holders(port)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = port;
        Holders::Unavailable(format!("{} is not supported", std::env::consts::OS))
    }
}

/// The holder text for a bind to `port` that failed with `error`, when it
/// failed because the address is in use; `None` for any other failure.
///
/// A lookup on the bind's own failure, never a check before it (section 3.4).
#[must_use]
pub fn refused_bind(port: u16, error: &std::io::Error) -> Option<String> {
    (error.kind() == std::io::ErrorKind::AddrInUse).then(|| holders(port).describe(port))
}

/// The state word for a Linux `/proc/net/tcp` state, as upstream maps it.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn linux_state(hex: &str) -> &'static str {
    match u8::from_str_radix(hex, 16) {
        Ok(0x01) => "established",
        Ok(0x02) => "syn-sent",
        Ok(0x03) => "syn-received",
        Ok(0x04) => "fin-wait-1",
        Ok(0x05) => "fin-wait-2",
        Ok(0x06) => "time-wait",
        Ok(0x07) => "closed",
        Ok(0x08) => "close-wait",
        Ok(0x09) => "last-ack",
        Ok(0x0A) => "listen",
        Ok(0x0B) => "closing",
        _ => "unknown",
    }
}

/// The state word for a BSD `tcpsi_state`, as upstream maps it.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn bsd_state(raw: i32) -> &'static str {
    match raw {
        0 => "closed",
        1 => "listen",
        2 => "syn-sent",
        3 => "syn-received",
        4 => "established",
        5 => "close-wait",
        6 => "fin-wait-1",
        7 => "closing",
        8 => "last-ack",
        9 => "fin-wait-2",
        10 => "time-wait",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A platform whose answers the test states.
    struct Stated {
        members: Result<Vec<u32>, String>,
        reads: BTreeMap<u32, Result<Vec<Socket>, Option<String>>>,
        tables: Option<String>,
        slow: Option<Duration>,
    }

    impl Platform for Stated {
        fn members(&self, _group: u32) -> Result<Vec<u32>, String> {
            if let Some(slow) = self.slow {
                std::thread::sleep(slow);
            }
            self.members.clone()
        }
        fn read(&self, pid: u32) -> Result<Read, String> {
            if let Some(why) = &self.tables {
                return Err(why.clone());
            }
            Ok(match self.reads.get(&pid) {
                Some(Ok(sockets)) => Read::Sockets(sockets.clone()),
                Some(Err(Some(why))) => Read::Unread(why.clone()),
                Some(Err(None)) | None => Read::Exited,
            })
        }
        fn name(&self, pid: u32) -> String {
            format!("p{pid}")
        }
    }

    fn tcp(address: &str, state: &'static str) -> Socket {
        Socket {
            protocol: Protocol::Tcp,
            local: address.parse().unwrap(),
            state,
        }
    }

    fn stated() -> Stated {
        Stated {
            members: Ok(vec![30, 10, 20]),
            reads: BTreeMap::from([
                (
                    10,
                    Ok(vec![
                        Socket {
                            protocol: Protocol::Udp,
                            local: "127.0.0.1:53".parse().unwrap(),
                            state: "unknown",
                        },
                        tcp("[::1]:80", "listen"),
                        tcp("127.0.0.1:5173", "listen"),
                        tcp("127.0.0.1:5173", "listen"),
                    ]),
                ),
                (20, Ok(Vec::new())),
                (30, Ok(vec![tcp("127.0.0.1:5173", "listen")])),
            ]),
            tables: None,
            slow: None,
        }
    }

    /// R-2: entries are named and ordered by pid, protocol, local address and
    /// state, the same sockets produce the same bytes, and a socket two
    /// members share is each member's own entry (upstream limit 1).
    #[test]
    fn census_r2_a_taken_census_names_each_socket_in_a_fixed_order() {
        let census = take(stated(), 10, CensusPath::Completed, DEADLINE);
        assert_eq!(census.state, CensusState::Taken);
        let entries = census.entries.clone().unwrap();
        let lines: Vec<_> = entries
            .iter()
            .map(|e| {
                format!(
                    "{} {} {} {} {}",
                    e.pid, e.protocol, e.local_address, e.state, e.process_name
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                "10 tcp 127.0.0.1:5173 listen p10",
                "10 tcp [::1]:80 listen p10",
                "10 udp 127.0.0.1:53 unknown p10",
                "30 tcp 127.0.0.1:5173 listen p30",
            ]
        );
        let again = take(stated(), 10, CensusPath::Completed, DEADLINE);
        assert_eq!(
            serde_json::to_vec(&census).unwrap(),
            serde_json::to_vec(&again).unwrap()
        );
        let value = serde_json::to_value(&census).unwrap();
        assert_eq!(value["entries"][0]["localAddress"], "127.0.0.1:5173");
        assert_eq!(value["entries"][0]["processName"], "p10");
        assert_eq!(value["path"], "completed");
        assert_eq!(value["state"], "taken");
    }

    /// R-2 and section 3.7: a member that cannot be read makes the census
    /// partial and is named; one that exited is named and does not.
    #[test]
    fn census_r2_an_unreadable_member_is_partial_and_an_exited_one_is_not() {
        let mut s = stated();
        s.reads.insert(20, Err(None));
        let exited = take(s, 10, CensusPath::Deadline, DEADLINE);
        assert_eq!(exited.state, CensusState::Taken);
        assert_eq!(
            exited.unread,
            [Unread {
                pid: 20,
                reason: EXITED.into()
            }]
        );

        let mut s = stated();
        s.reads
            .insert(20, Err(Some("operation not permitted".into())));
        let partial = take(s, 10, CensusPath::Stopped, DEADLINE);
        assert_eq!(partial.state, CensusState::Partial);
        assert_eq!(partial.unread[0].pid, 20);
        assert_eq!(partial.entries.as_ref().unwrap().len(), 4);
        assert!(
            partial
                .describe()
                .contains(&"pid 20 not read: operation not permitted".to_string())
        );
    }

    /// R-2 and section 3.7: a census that cannot be taken is unavailable
    /// with its reason, and never carries a list, empty or not.
    #[test]
    fn census_r2_an_unavailable_census_is_never_an_empty_list() {
        let mut s = stated();
        s.tables = Some("permission denied".into());
        let tables = take(s, 10, CensusPath::Completed, DEADLINE);
        assert_eq!(tables.state, CensusState::Unavailable);
        assert!(
            tables
                .reason
                .as_deref()
                .unwrap()
                .starts_with("the socket tables could not be read"),
            "{tables:?}"
        );
        assert_eq!(tables.entries, None);
        let value = serde_json::to_value(&tables).unwrap();
        assert!(value.get("entries").is_none(), "{value}");

        let mut s = stated();
        s.members = Err("no listing".into());
        let listing = take(s, 10, CensusPath::Completed, DEADLINE);
        assert_eq!(listing.state, CensusState::Unavailable);
        assert_eq!(listing.entries, None);

        let unsupported = Census::unsupported(7, CensusPath::Deadline);
        assert_eq!(unsupported.entries, None);
        assert_eq!(unsupported.platform.as_deref(), Some(std::env::consts::OS));
        assert_eq!(
            unsupported.describe()[0],
            format!("unsupported: {}", std::env::consts::OS)
        );
    }

    /// R-6: a census that has not finished at its deadline is abandoned and
    /// recorded unavailable with the reason deadline, and the caller is not
    /// held past it.
    #[test]
    fn census_r6_a_census_past_its_deadline_is_abandoned_as_unavailable() {
        let mut s = stated();
        s.slow = Some(Duration::from_secs(5));
        let started = std::time::Instant::now();
        let census = take(s, 10, CensusPath::Completed, Duration::from_millis(50));
        assert!(started.elapsed() < Duration::from_secs(4));
        assert_eq!(census.state, CensusState::Unavailable);
        assert_eq!(census.reason.as_deref(), Some(DEADLINE_REASON));
        assert_eq!(census.entries, None);
    }

    /// Section 3.1: a group found gone is taken with no members.
    #[test]
    fn census_r1_a_group_already_gone_is_taken_and_empty() {
        let gone = Census::gone(9, CensusPath::Completed);
        assert_eq!(gone.state, CensusState::Taken);
        assert_eq!(gone.entries, Some(Vec::new()));
        assert_eq!(gone.describe(), ["no socket held"]);
    }

    /// R-4: the refusal's text for each answer, and a bind that failed for
    /// another reason gains nothing.
    #[test]
    fn holder_r4_the_refusal_names_each_holder_or_why_none_was_found() {
        let found = Holders::Found(vec![
            Holder {
                pid: 4,
                process_name: "server".into(),
            },
            Holder {
                pid: 9,
                process_name: "worker".into(),
            },
        ]);
        assert_eq!(
            found.describe(5173),
            "port 5173 is held by pid 4 (server), pid 9 (worker)"
        );
        assert!(Holders::NotVisible.describe(1).contains("not-visible"));
        assert!(
            Holders::Unavailable("x".into())
                .describe(1)
                .contains("unavailable, x")
        );
        let other = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(refused_bind(1, &other), None);
    }

    #[test]
    fn holder_r4_only_loopback_and_wildcard_addresses_hold_a_local_port() {
        for held in [
            "127.0.0.1:1",
            "0.0.0.0:1",
            "[::1]:1",
            "[::]:1",
            "[::ffff:127.0.0.1]:1",
        ] {
            assert!(loopback_or_wildcard(&held.parse().unwrap()), "{held}");
        }
        for not in ["192.0.2.1:1", "[2001:db8::1]:1", "[::ffff:192.0.2.1]:1"] {
            assert!(!loopback_or_wildcard(&not.parse().unwrap()), "{not}");
        }
    }

    #[test]
    fn census_r2_state_words_follow_upstream() {
        assert_eq!(linux_state("0A"), "listen");
        assert_eq!(linux_state("01"), "established");
        assert_eq!(linux_state("zz"), "unknown");
        assert_eq!(bsd_state(1), "listen");
        assert_eq!(bsd_state(4), "established");
        assert_eq!(bsd_state(99), "unknown");
    }
}
