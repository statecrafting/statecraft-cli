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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use ureq::Timeout;

    /// Spec 213 section 3.2: the plain `http` side has this resolver and no
    /// other, and it answers from what is written here. A name it does not
    /// hold is refused, not passed on.
    #[test]
    fn localhost_is_two_fixed_addresses_and_no_other_resolver_is_asked() {
        let resolve = |url: &str| {
            let timeout = NextTimeout {
                after: Duration::from_secs(1).into(),
                reason: Timeout::Resolve,
            };
            let found = Loopback.resolve(&url.parse().unwrap(), &Config::default(), timeout);
            found.map(|a| a.iter().map(ToString::to_string).collect::<Vec<_>>())
        };
        for (url, expected) in [
            (
                "http://localhost:9000/x",
                &["127.0.0.1:9000", "[::1]:9000"][..],
            ),
            ("http://localhost/x", &["127.0.0.1:80", "[::1]:80"]),
            ("http://127.0.0.1:9000/x", &["127.0.0.1:9000"]),
            ("http://[::1]:9000/x", &["[::1]:9000"]),
        ] {
            assert_eq!(resolve(url).unwrap(), expected, "{url}");
        }
        for url in ["http://localhost.:9000/x", "http://cell.example/x"] {
            let refused = resolve(url).unwrap_err();
            assert!(matches!(refused, ureq::Error::HostNotFound), "{refused}");
        }
        // The client asks this resolver: with the dot, the system's own would
        // answer with this computer, where something listens.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = crate::http::Http::new()
            .direct
            .get(format!("http://localhost.:{port}/"))
            .call();
        assert!(matches!(asked, Err(ureq::Error::HostNotFound)), "{asked:?}");
        assert!(listener.accept().is_err());
    }
}
