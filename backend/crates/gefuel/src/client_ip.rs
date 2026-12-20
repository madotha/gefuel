//! The client's IP address, as far as it can be trusted.
//!
//! `X-Forwarded-For` is read only when the direct peer is one of
//! `TRUSTED_PROXIES`; the right-most address that is not a trusted proxy is the
//! client. Anything else in the header is ignored, so a client cannot choose
//! its own address and dodge rate limits or lockouts.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::atomic::{AtomicBool, Ordering},
};

use axum::{
    extract::{ConnectInfo, Request},
    http::HeaderMap,
};
use ipnet::{IpNet, Ipv6Net};

/// The client address of a request, put into the request extensions by
/// [`ClientIp::resolve`] (called by the web layer for every request).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClientIp(pub IpAddr);

impl ClientIp {
    /// Determines the client address of `request`. Without connection info (only
    /// in tests that call the router directly) the unspecified address is used, so
    /// such requests share one bucket instead of escaping the limits.
    pub fn resolve(request: &Request, trusted_proxies: &[IpNet]) -> Self {
        let peer = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |info| info.0.ip());
        if probably_misconfigured(peer, request.headers(), trusted_proxies) {
            warn_once();
        }
        Self(client_ip(peer, request.headers(), trusted_proxies))
    }

    /// The network that rate limits and lockouts count by: the address itself
    /// for IPv4, its /64 for IPv6 (one subscriber usually gets a whole /64, so
    /// counting single IPv6 addresses would be trivial to dodge).
    #[must_use]
    pub fn network(self) -> IpNet {
        match self.0 {
            IpAddr::V4(v4) => IpNet::from(IpAddr::V4(v4)),
            IpAddr::V6(v6) => Ipv6Net::new(v6, 64).map_or_else(
                |_| IpNet::from(IpAddr::V6(v6)),
                |net| IpNet::V6(net.trunc()),
            ),
        }
    }
}

/// The client address for a request that came from `peer` with `headers`.
#[must_use]
pub fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted_proxies: &[IpNet]) -> IpAddr {
    let peer = canonical(peer);
    if !is_trusted(peer, trusted_proxies) {
        return peer;
    }
    // All X-Forwarded-For headers, in order, as one list of hops (left = oldest).
    let hops: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .collect();
    let mut client = peer;
    for hop in hops.iter().rev() {
        // An unparsable entry ends the walk: everything left of it is unverifiable,
        // so the last trusted hop is the best we know.
        let Ok(address) = hop.parse::<IpAddr>().map(canonical) else {
            return client;
        };
        client = address;
        if !is_trusted(address, trusted_proxies) {
            return address;
        }
    }
    client
}

/// `X-Forwarded-For` from a private or loopback peer while `TRUSTED_PROXIES`
/// is empty: most likely a reverse proxy nobody told us about, and then every
/// client shares the proxy's address (and its rate limits and pauses).
#[must_use]
pub fn probably_misconfigured(
    peer: IpAddr,
    headers: &HeaderMap,
    trusted_proxies: &[IpNet],
) -> bool {
    trusted_proxies.is_empty()
        && headers.contains_key("x-forwarded-for")
        && crate::auth::throttle::is_internal(canonical(peer))
}

/// One loud line per process; no header content (it is client-controlled).
fn warn_once() {
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !WARNED.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            "requests arrive with X-Forwarded-For from a private address, but TRUSTED_PROXIES \
             is empty: all clients behind the proxy share one address for rate limits and login \
             pauses. Set TRUSTED_PROXIES to the proxy's address or network."
        );
    }
}

fn is_trusted(address: IpAddr, trusted_proxies: &[IpNet]) -> bool {
    trusted_proxies.iter().any(|net| net.contains(&address))
}

/// `::ffff:192.0.2.1` and `192.0.2.1` are the same client.
fn canonical(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 @ IpAddr::V4(_) => v4,
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn nets(list: &[&str]) -> Vec<IpNet> {
        list.iter().map(|n| n.parse().unwrap()).collect()
    }

    fn forwarded(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append("x-forwarded-for", HeaderValue::from_str(value).unwrap());
        }
        headers
    }

    #[test]
    fn header_is_ignored_without_trusted_proxies() {
        let headers = forwarded(&["203.0.113.7"]);
        assert_eq!(
            client_ip(ip("198.51.100.1"), &headers, &[]),
            ip("198.51.100.1")
        );
    }

    #[test]
    fn header_is_ignored_from_an_untrusted_peer() {
        let headers = forwarded(&["203.0.113.7"]);
        let trusted = nets(&["198.51.100.0/24"]);
        assert_eq!(
            client_ip(ip("192.0.2.9"), &headers, &trusted),
            ip("192.0.2.9")
        );
    }

    #[test]
    fn rightmost_untrusted_hop_is_the_client() {
        let trusted = nets(&["198.51.100.0/24"]);
        // The client put a fake address in front; the proxy appended the real one.
        let headers = forwarded(&["1.2.3.4, 203.0.113.7"]);
        assert_eq!(
            client_ip(ip("198.51.100.1"), &headers, &trusted),
            ip("203.0.113.7")
        );
        // Several proxies, and several header lines.
        let headers = forwarded(&["1.2.3.4", "203.0.113.7, 198.51.100.2"]);
        assert_eq!(
            client_ip(ip("198.51.100.1"), &headers, &trusted),
            ip("203.0.113.7")
        );
    }

    #[test]
    fn garbage_stops_the_walk() {
        let trusted = nets(&["198.51.100.0/24"]);
        let headers = forwarded(&["203.0.113.7, not-an-ip, 198.51.100.2"]);
        assert_eq!(
            client_ip(ip("198.51.100.1"), &headers, &trusted),
            ip("198.51.100.2")
        );
        let empty = forwarded(&[""]);
        assert_eq!(
            client_ip(ip("198.51.100.1"), &empty, &trusted),
            ip("198.51.100.1")
        );
    }

    #[test]
    fn all_trusted_gives_the_leftmost() {
        let trusted = nets(&["198.51.100.0/24"]);
        let headers = forwarded(&["198.51.100.3, 198.51.100.2"]);
        assert_eq!(
            client_ip(ip("198.51.100.1"), &headers, &trusted),
            ip("198.51.100.3")
        );
    }

    #[test]
    fn a_proxy_without_trusted_proxies_is_noticed() {
        let proxy = ip("172.18.0.2"); // repo-check: allow (test fixture)
        let headers = forwarded(&["203.0.113.7"]);
        assert!(probably_misconfigured(proxy, &headers, &[]));
        assert!(probably_misconfigured(
            ip("::ffff:127.0.0.1"),
            &headers,
            &[]
        ));
        // Not when configured, not without the header, not from a public peer.
        let trusted = nets(&["172.18.0.0/16"]); // repo-check: allow (test fixture)
        assert!(!probably_misconfigured(proxy, &headers, &trusted));
        assert!(!probably_misconfigured(proxy, &HeaderMap::new(), &[]));
        assert!(!probably_misconfigured(ip("198.51.100.1"), &headers, &[]));
    }

    #[test]
    fn mapped_ipv4_is_ipv4() {
        assert_eq!(
            client_ip(ip("::ffff:192.0.2.1"), &HeaderMap::new(), &[]),
            ip("192.0.2.1")
        );
    }

    #[test]
    fn ipv6_counts_per_64() {
        let a = ClientIp(ip("2001:db8:1:2:aaaa::1")).network();
        let b = ClientIp(ip("2001:db8:1:2:bbbb::2")).network();
        let c = ClientIp(ip("2001:db8:1:3::1")).network();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(
            ClientIp(ip("192.0.2.1")).network(),
            "192.0.2.1/32".parse::<IpNet>().unwrap()
        );
    }
}
