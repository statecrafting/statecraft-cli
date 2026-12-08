//! Linux: `/proc` read with `std::fs`.
//!
//! Copied from `listeners` 0.6.1 `src/platform/linux/` and narrowed (see
//! `PROVENANCE.md`): the table parsing is upstream's; the traversal reads
//! each member's own `/proc/<pid>/net/*`, records every member holding an
//! inode, and turns each failure upstream swallows into an unread member or
//! an `unavailable` census. The root is a parameter so the traversal can be
//! exercised over a constructed tree on any Unix host.

use super::{Holder, Holders, Platform, Protocol, Read, Socket, linux_state, loopback_or_wildcard};
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// The four tables, the protocol each lists, whether it is IPv6, and
/// whether a kernel may lack it (IPv6 disabled).
const TABLES: [(&str, Protocol, bool); 4] = [
    ("tcp", Protocol::Tcp, false),
    ("tcp6", Protocol::Tcp, true),
    ("udp", Protocol::Udp, false),
    ("udp6", Protocol::Udp, true),
];

/// `/proc`, or a tree shaped like it.
pub(super) struct Proc {
    root: PathBuf,
}

impl Proc {
    #[cfg(target_os = "linux")]
    pub(super) fn live() -> Self {
        Self {
            root: PathBuf::from("/proc"),
        }
    }

    #[cfg(test)]
    pub(super) fn at(root: &Path) -> Self {
        Self { root: root.into() }
    }

    /// The pids under the root.
    fn pids(&self) -> std::io::Result<Vec<u32>> {
        let mut pids: Vec<u32> = std::fs::read_dir(&self.root)?
            .filter_map(Result::ok)
            .filter_map(|e| u32::from_str(&e.file_name().to_string_lossy()).ok())
            .collect();
        pids.sort_unstable();
        Ok(pids)
    }

    /// The socket inodes `pid`'s descriptors name.
    fn inodes(&self, pid: u32) -> std::io::Result<BTreeSet<u64>> {
        let dir = self.root.join(pid.to_string()).join("fd");
        let mut inodes = BTreeSet::new();
        for entry in std::fs::read_dir(&dir)? {
            let Ok(entry) = entry else { continue };
            // A descriptor closed between the listing and the read is gone,
            // not an error about the process.
            if let Ok(link) = std::fs::read_link(entry.path())
                && let Some(inode) = socket_inode(&link.to_string_lossy())
            {
                inodes.insert(inode);
            }
        }
        Ok(inodes)
    }

    /// Every socket in the tables `net` holds, with its inode; only the TCP
    /// tables when `tcp_only`, which is all a port's holder needs.
    fn tables(&self, net: &Path, tcp_only: bool) -> Result<Vec<(u64, Socket)>, String> {
        let mut sockets = Vec::new();
        for (file, protocol, v6) in TABLES {
            if tcp_only && protocol != Protocol::Tcp {
                continue;
            }
            let text = match std::fs::read(net.join(file)) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(e) if v6 && e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("{}: {e}", net.join(file).display())),
            };
            for line in text.lines().skip(1) {
                if let Some(entry) = table_entry(line, protocol, v6) {
                    sockets.push(entry);
                }
            }
        }
        Ok(sockets)
    }

    /// Spec 096 section 3.4 on Linux: the supervisor's own namespace's TCP
    /// tables, then every readable process's descriptors.
    pub(super) fn holders(&self, port: u16) -> Holders {
        let sockets = match self.tables(&self.root.join("self").join("net"), true) {
            Ok(sockets) => sockets,
            Err(why) => return Holders::Unavailable(format!("the socket tables: {why}")),
        };
        let wanted: BTreeSet<u64> = sockets
            .into_iter()
            .filter(|(_, s)| {
                s.protocol == Protocol::Tcp
                    && s.local.port() == port
                    && loopback_or_wildcard(&s.local)
            })
            .map(|(inode, _)| inode)
            .collect();
        if wanted.is_empty() {
            return Holders::NotVisible;
        }
        let pids = match self.pids() {
            Ok(pids) => pids,
            Err(e) => return Holders::Unavailable(format!("the process listing: {e}")),
        };
        let found: Vec<Holder> = pids
            .into_iter()
            .filter(|pid| {
                // Another user's descriptors are not readable: skipped, and
                // the answer says not-visible when nothing readable holds it.
                self.inodes(*pid)
                    .is_ok_and(|inodes| !inodes.is_disjoint(&wanted))
            })
            .map(|pid| Holder {
                pid,
                process_name: self.name(pid),
            })
            .collect();
        if found.is_empty() {
            Holders::NotVisible
        } else {
            Holders::Found(found)
        }
    }
}

impl Platform for Proc {
    fn members(&self, group: u32) -> Result<Vec<u32>, String> {
        let pids = self.pids().map_err(|e| e.to_string())?;
        Ok(pids
            .into_iter()
            .filter(|pid| {
                std::fs::read(self.root.join(pid.to_string()).join("stat"))
                    .ok()
                    .and_then(|stat| process_group(&String::from_utf8_lossy(&stat)))
                    == Some(group)
            })
            .collect())
    }

    fn read(&self, pid: u32) -> Result<Read, String> {
        let process = self.root.join(pid.to_string());
        let inodes = match self.inodes(pid) {
            Ok(inodes) => inodes,
            Err(_) if !process.exists() => return Ok(Read::Exited),
            Err(e) => return Ok(Read::Unread(format!("its descriptors: {e}"))),
        };
        if inodes.is_empty() {
            return Ok(Read::Sockets(Vec::new()));
        }
        // The member's own tables, so a member in another network namespace
        // is described by its own (upstream limit 3).
        let sockets = match self.tables(&process.join("net"), false) {
            Ok(sockets) => sockets,
            Err(_) if !process.exists() => return Ok(Read::Exited),
            Err(why) => return Err(why),
        };
        Ok(Read::Sockets(
            sockets
                .into_iter()
                .filter(|(inode, _)| inodes.contains(inode))
                .map(|(_, s)| s)
                .collect(),
        ))
    }

    fn name(&self, pid: u32) -> String {
        std::fs::read(self.root.join(pid.to_string()).join("stat"))
            .ok()
            .and_then(|stat| command(&String::from_utf8_lossy(&stat)))
            .unwrap_or_else(|| "unknown".to_string())
    }
}

/// The inode of a descriptor link of the form `socket:[<inode>]`.
fn socket_inode(link: &str) -> Option<u64> {
    let inode = link.strip_prefix("socket:[")?.strip_suffix(']')?;
    u64::from_str(inode).ok()
}

/// The name between the first `(` and the last `)` of a `stat` line.
fn command(stat: &str) -> Option<String> {
    let start = stat.find('(')?;
    let end = stat.rfind(')')?;
    (start < end).then(|| stat[start + 1..end].to_string())
}

/// The `pgrp` field of a `stat` line: the third after the command.
fn process_group(stat: &str) -> Option<u32> {
    let after = &stat[stat.rfind(')')? + 1..];
    u32::from_str(after.split_whitespace().nth(2)?).ok()
}

/// One table line: local address, state and inode, as upstream reads them.
fn table_entry(line: &str, protocol: Protocol, v6: bool) -> Option<(u64, Socket)> {
    let mut s = line.split_whitespace();
    let local_hex = s.nth(1)?;
    let state_hex = s.nth(1)?;
    let state = match protocol {
        Protocol::Tcp => linux_state(state_hex),
        Protocol::Udp => "unknown",
    };
    let (ip_hex, port_hex) = local_hex.split_once(':')?;
    let ip = if v6 {
        v6_address(ip_hex)?
    } else {
        v4_address(ip_hex)?
    };
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let inode = u64::from_str(s.nth(5)?).ok()?;
    Some((
        inode,
        Socket {
            protocol,
            local: SocketAddr::new(ip, port),
            state,
        },
    ))
}

fn v4_address(hex: &str) -> Option<IpAddr> {
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(IpAddr::V4(Ipv4Addr::from(u32::from_be(n))))
}

fn v6_address(hex: &str) -> Option<IpAddr> {
    #[cfg(target_endian = "little")]
    let read_endian = u32::from_le_bytes;
    #[cfg(target_endian = "big")]
    let read_endian = u32::from_be_bytes;
    if hex.len() != 32 {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    let word = |i: usize| read_endian([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let mut octets = [0u8; 16];
    for (i, chunk) in octets.chunks_mut(4).enumerate() {
        chunk.copy_from_slice(&word(i * 4).to_be_bytes());
    }
    Some(IpAddr::V6(Ipv6Addr::from(octets)))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::sockets::{CensusPath, CensusState, DEADLINE, take};

    const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1 0000000000000000 100 0 0 10 0\n   1: 0100007F:0016 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  1000        0 5151 1 0000000000000000 100 0 0 10 0\n";
    const TCP6: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 00000000000000000000000001000000:0050 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 6161 1 0000000000000000 100 0 0 10 0\n";
    const UDP: &str = "   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n  0: 0100007F:0035 00000000:0000 07 00000000:00000000 00:00000000 00000000  1000        0 7171 2 0000000000000000 0\n";

    /// A process in the constructed tree: its stat line, its descriptor
    /// links, and its tables.
    fn process(root: &Path, pid: u32, name: &str, group: u32, links: &[&str], tables: bool) {
        let dir = root.join(pid.to_string());
        std::fs::create_dir_all(dir.join("fd")).unwrap();
        std::fs::write(
            dir.join("stat"),
            format!("{pid} ({name}) S 1 {group} {group} 0 -1 4194304 0 0\n"),
        )
        .unwrap();
        for (i, link) in links.iter().enumerate() {
            std::os::unix::fs::symlink(link, dir.join("fd").join((i + 3).to_string())).unwrap();
        }
        if tables {
            std::fs::create_dir_all(dir.join("net")).unwrap();
            std::fs::write(dir.join("net").join("tcp"), TCP).unwrap();
            std::fs::write(dir.join("net").join("tcp6"), TCP6).unwrap();
            std::fs::write(dir.join("net").join("udp"), UDP).unwrap();
            std::fs::write(dir.join("net").join("udp6"), "header\n").unwrap();
        }
    }

    #[test]
    fn census_r5_upstream_table_lines_parse_as_upstream_read_them() {
        let lines: Vec<_> = TCP
            .lines()
            .skip(1)
            .filter_map(|l| table_entry(l, Protocol::Tcp, false))
            .collect();
        assert_eq!(
            table_entry(TCP.lines().next().unwrap(), Protocol::Tcp, false),
            None
        );
        assert_eq!(lines[0].0, 4242);
        assert_eq!(lines[0].1.local, "127.0.0.1:5173".parse().unwrap());
        assert_eq!(lines[0].1.state, "listen");
        assert_eq!(lines[1].1.state, "established");
        let v6 = table_entry(TCP6.lines().nth(1).unwrap(), Protocol::Tcp, true).unwrap();
        assert_eq!(v6.1.local, "[::1]:80".parse().unwrap());
        assert_eq!(socket_inode("socket:[4242]"), Some(4242));
        assert_eq!(socket_inode("pipe:[4242]"), None);
        assert_eq!(socket_inode("/dev/null"), None);
        let stat = "77 (a (b) c) S 1 76 76 0";
        assert_eq!(command(stat).as_deref(), Some("a (b) c"));
        assert_eq!(process_group(stat), Some(76));
    }

    /// R-2 over a constructed `/proc`: members by process group, each
    /// member's own tables, a shared inode recorded for every holder, and a
    /// process outside the group not counted.
    #[test]
    fn census_r2_members_are_read_from_their_own_tables() {
        let root = tempfile::tempdir().unwrap();
        process(
            root.path(),
            100,
            "leader",
            100,
            &["socket:[4242]", "/dev/null"],
            true,
        );
        process(
            root.path(),
            101,
            "worker",
            100,
            &["socket:[4242]", "socket:[7171]"],
            true,
        );
        process(root.path(), 200, "outsider", 200, &["socket:[6161]"], true);
        let census = take(Proc::at(root.path()), 100, CensusPath::Completed, DEADLINE);
        assert_eq!(census.state, CensusState::Taken, "{census:?}");
        let lines: Vec<_> = census
            .entries
            .unwrap()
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
                "100 tcp 127.0.0.1:5173 listen leader",
                "101 tcp 127.0.0.1:5173 listen worker",
                "101 udp 127.0.0.1:53 unknown worker",
            ]
        );
    }

    /// Section 3.7: tables that cannot be read make the census unavailable,
    /// never an empty list.
    #[test]
    fn census_v1_unreadable_tables_are_unavailable_with_their_reason() {
        let root = tempfile::tempdir().unwrap();
        process(root.path(), 100, "leader", 100, &["socket:[4242]"], false);
        let census = take(Proc::at(root.path()), 100, CensusPath::Deadline, DEADLINE);
        assert_eq!(census.state, CensusState::Unavailable);
        assert!(census.reason.unwrap().contains("socket tables"));
        assert_eq!(census.entries, None);
    }

    /// R-4 over a constructed `/proc`: every process holding the port's
    /// inode is named, and a port nobody readable holds is not-visible.
    #[test]
    fn holder_r4_each_holder_of_a_port_is_named() {
        let root = tempfile::tempdir().unwrap();
        process(root.path(), 100, "server", 100, &["socket:[4242]"], true);
        process(root.path(), 300, "forked", 100, &["socket:[4242]"], false);
        std::fs::create_dir_all(root.path().join("self")).unwrap();
        std::fs::create_dir_all(root.path().join("self").join("net")).unwrap();
        for (file, text) in [("tcp", TCP), ("tcp6", TCP6)] {
            std::fs::write(root.path().join("self").join("net").join(file), text).unwrap();
        }
        let proc = Proc::at(root.path());
        assert_eq!(
            proc.holders(5173),
            Holders::Found(vec![
                Holder {
                    pid: 100,
                    process_name: "server".into()
                },
                Holder {
                    pid: 300,
                    process_name: "forked".into()
                },
            ])
        );
        assert_eq!(proc.holders(80), Holders::NotVisible);
        assert_eq!(proc.holders(9), Holders::NotVisible);
        std::fs::remove_file(root.path().join("self").join("net").join("tcp")).unwrap();
        assert!(matches!(proc.holders(5173), Holders::Unavailable(_)));
    }
}
