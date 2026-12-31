//! How a plain `http` cell is reached: at a loopback address of this computer
//! and nowhere else.
//!
//! `localhost` is never looked up, since a resolver may send a name anywhere,
//! and the agent built on this uses no proxy: one would receive the request
//! unencrypted, and `localhost` would be the proxy's own computer.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

/// The addresses a plain `http` host stands for, in the order they are tried.
/// `None` for a host that is not this computer's own.
pub(crate) fn addresses(host: &str) -> Option<&'static [std::net::IpAddr]> {
    const V4: std::net::IpAddr = std::net::IpAddr::V4(Ipv4Addr::LOCALHOST);
    const V6: std::net::IpAddr = std::net::IpAddr::V6(Ipv6Addr::LOCALHOST);
    match host {
        "localhost" => Some(&[V4, V6]),
        "127.0.0.1" => Some(&[V4]),
        "[::1]" => Some(&[V6]),
        _ => None,
    }
}

/// Answers for this computer's own names without asking the system.
#[derive(Debug)]
pub(crate) struct Loopback;

impl Resolver for Loopback {
    fn resolve(
        &self,
        uri: &Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let known = uri.host().and_then(addresses);
        let ips = known.ok_or(ureq::Error::HostNotFound)?;
        let mut found = self.empty();
        for ip in ips {
            found.push(SocketAddr::new(*ip, uri.port_u16().unwrap_or(80)));
        }
        Ok(found)
    }
}
