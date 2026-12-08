# Provenance of `statecraft-adapter/src/sockets/`

The platform code in this directory was not written here. It is copied from
an MIT crate and narrowed, as spec `096-attempt-socket-census` section 3.5
requires, and recorded rather than absorbed so a later reader can re-derive
every difference.

## Where it came from

| | |
|---|---|
| Upstream repository | `https://github.com/GyulyVGC/listeners` |
| Tag | `v0.6.1` |
| Commit | `70d169cef80f2dcbc80759a37045a7889fa9f473` |
| Licence | MIT, copyright 2024 Giuliano Bellini (notice below) |
| Received under | statecraft-cli spec `096-attempt-socket-census` (copy, not depend: its section 5, 2026-12-04) |

Upstream files read and copied from:

- `src/platform/macos/c_libproc.rs`
- `src/platform/macos/c_proc_fd_info.rs`
- `src/platform/macos/c_socket_fd_info.rs`
- `src/platform/macos/statics.rs`
- `src/platform/macos/proc_pid.rs`
- `src/platform/macos/socket_fd.rs`
- `src/platform/macos/proto_listener.rs`
- `src/platform/macos/proc_name.rs`
- `src/platform/macos/proc_path.rs` (read; not kept)
- `src/platform/macos/mod.rs`
- `src/platform/linux/helpers.rs`
- `src/platform/linux/proc_fd.rs`
- `src/platform/linux/proc_info.rs`
- `src/platform/linux/proto_listener.rs`
- `src/platform/linux/statics.rs`
- `src/platform/linux/mod.rs`
- `src/lib.rs` (`SocketState::from_linux` and `SocketState::from_bsd`)

Where each landed:

| Here | From |
|---|---|
| `macos/ffi.rs` | `c_libproc.rs`, `c_proc_fd_info.rs`, `c_socket_fd_info.rs`, `statics.rs` |
| `macos/mod.rs` | `proc_pid.rs`, `socket_fd.rs`, `proto_listener.rs`, `proc_name.rs`, `mod.rs` |
| `linux.rs` | `helpers.rs`, `proc_fd.rs`, `proc_info.rs`, `proto_listener.rs`, `mod.rs` |
| `mod.rs` (`linux_state`, `bsd_state`) | `lib.rs` |

`mod.rs` is otherwise this repository's own: the census and holder types,
the deadline, the ordering and the record shape are spec 096's, not
upstream's.

## The licence

The upstream notice, verbatim:

```text
MIT License

Copyright (c) 2024 Giuliano Bellini

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Every change

Narrowing (spec 096 section 3.5):

1. Upstream's whole-system `get_all` is not kept. Two functions remain:
   the sockets a set of pids holds (`census`) and the holders of one local
   TCP port (`holders`).
2. macOS lists the census's members with `proc_listpids(PROC_PGRP_ONLY,
   group)` rather than `PROC_ALL_PIDS`; the constant `PROC_PGRP_ONLY` (2)
   is added to the copied `statics`. The holder lookup keeps
   `PROC_ALL_PIDS` and is the one whole-system scan.
3. Linux replaces upstream's `rustix` calls (`openat`, `Dir`,
   `readlinkat`, the `O_PATH` probe in `statics.rs`) with `std::fs`, so the
   crate takes no new dependency. `statics.rs`'s `O_PATH_MAYBE` is not
   kept. The `/proc` root is a parameter so the traversal can be tested over
   a constructed tree.
4. macOS keeps the `extern "C"` declarations and `#[repr(C)]` structures as
   upstream wrote them, under an item-level `#[allow(unsafe_code)]` on the
   `macos` module, and `#![allow(dead_code)]` on `ffi.rs` because most
   structure fields are layout only. `proc_pidpath` and its `ProcPath`
   cache are dropped: the executable path is not recorded.
5. `byteorder` is replaced by the standard library: the port is
   `u16::from_be_bytes` of the first two bytes of `insi_lport`'s
   little-endian bytes (upstream's `NetworkEndian::read_u16`), and the IPv6
   slot is `Ipv6Addr::from` its sixteen bytes (upstream's
   `read_u16_into`).
6. Upstream's `Protocol`, `SocketState`, `ProtoListener`, `Listener` and
   `Process` types are replaced by this module's `Protocol`, `Socket`,
   `CensusEntry` and `Holder`. The state mappings `from_linux` and
   `from_bsd` are kept as `linux_state` and `bsd_state`, answering the
   state word the record uses (`listen`, `established`, ...).
7. Upstream's `statics.rs` comment on `INI_IPV4` joins two clauses with the
   character U+2014; here they are joined with a colon (this repository's
   authored-content rule). The comment otherwise stands.

The limits upstream has, not inherited silently (spec 096 section 3.5):

8. A socket shared by several processes maps to one process in upstream's
   inode map and the first match in its port lookup. Here every member
   holding the inode is its own entry, and every holder of the port is
   named.
9. A process name that is not UTF-8 makes upstream's macOS path drop the
   socket. Here both platforms decode the name lossily and no entry is
   dropped for its name; a name that cannot be read at all is `unknown`.
10. Upstream reads `/proc/net/*`, the reader's network namespace. The
    census reads `/proc/<member>/net/*`, the member's. The holder lookup
    reads `/proc/self/net/*`, the supervisor's, because the port it bound
    is in its own namespace.
11. Every failure upstream swallows becomes evidence: a member whose
    descriptors cannot be read is an unread member with the platform's
    error (`partial`), one that has gone is `exited`, a member listing or
    socket tables that cannot be read make the census `unavailable` with
    the reason, and a holder lookup that finds nothing says `not-visible`
    or `unavailable`.

Corrections to upstream's reads:

12. macOS: `proc_pidfdinfo` is accepted only when it filled the whole
    `CSocketFdInfo`; upstream accepted any non-negative answer, which could
    read a partly unwritten structure.
13. macOS: `proc_listpids` and `proc_pidinfo` read only the entries the
    second call filled, and `errno` is cleared before `proc_pidinfo` so a
    process with no descriptor is not read as a failure.
14. Linux: a table line that does not parse is skipped, as upstream skips
    it, and a missing `tcp6` or `udp6` table (a kernel without IPv6) is
    empty rather than a failure; a missing `tcp` or `udp` table is a
    failure.

A later copy from a newer upstream is its own change with its own entry here.
