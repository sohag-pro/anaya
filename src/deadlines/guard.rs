//! Keeps feed fetches on the public internet. A feed address is typed by the owner, but a
//! redirect or a DNS answer could still point the server at itself or at the home network, so
//! every hop is checked before it is fetched.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::Url;

pub const BLOCKED: &str = "That address points inside a private network, so Anaya won't fetch it.";
pub const UNREADABLE: &str = "Enter the full calendar address, starting with https:// or webcal://.";

/// Turns what the owner pasted into the address to fetch. `webcal://` is the same feed over https.
pub fn normalize(input: &str) -> Result<Url, &'static str> {
    let input = input.trim();
    let rewritten = match input.get(..9) {
        Some(scheme) if scheme.eq_ignore_ascii_case("webcal://") => format!("https://{}", &input[9..]),
        _ => input.to_owned(),
    };
    let url = Url::parse(&rewritten).map_err(|_| UNREADABLE)?;
    if !matches!(url.scheme(), "https" | "http") || url.host().is_none() {
        return Err(UNREADABLE);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(UNREADABLE);
    }
    Ok(url)
}

fn private_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        // Shared address space used by carrier-grade NAT and some VPNs.
        || (a == 100 && (64..128).contains(&b))
}

fn private_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return private_v4(v4);
    }
    let first = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
}

pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => private_v4(v4),
        IpAddr::V6(v6) => private_v6(v6),
    }
}

/// Fails when the host is, or resolves to, a private, local or reserved address.
pub async fn check(url: &Url) -> Result<(), &'static str> {
    let host = match url.host() {
        Some(url::Host::Ipv4(ip)) => return if private_v4(ip) { Err(BLOCKED) } else { Ok(()) },
        Some(url::Host::Ipv6(ip)) => return if private_v6(ip) { Err(BLOCKED) } else { Ok(()) },
        Some(url::Host::Domain(domain)) => domain.to_owned(),
        None => return Err(UNREADABLE),
    };
    if host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".localhost") {
        return Err(BLOCKED);
    }
    let port = url.port_or_known_default().unwrap_or(443);
    let addresses = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| "Couldn't find that calendar server. Check the address.")?;
    let mut any = false;
    for address in addresses {
        any = true;
        if is_private(address.ip()) {
            return Err(BLOCKED);
        }
    }
    if any {
        Ok(())
    } else {
        Err("Couldn't find that calendar server. Check the address.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webcal_becomes_https_and_odd_addresses_are_refused() {
        assert_eq!(
            normalize("webcal://calendar.example.edu/feed.ics").unwrap().as_str(),
            "https://calendar.example.edu/feed.ics"
        );
        assert_eq!(normalize("ftp://example.com/feed.ics"), Err(UNREADABLE));
        assert_eq!(normalize("not a url"), Err(UNREADABLE));
        assert_eq!(normalize("https://user:pass@example.com/feed.ics"), Err(UNREADABLE));
    }

    #[test]
    fn private_and_reserved_ranges_are_blocked() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.10",
            "169.254.169.254",
            "100.100.1.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:192.168.1.1",
        ] {
            assert!(is_private(ip.parse().unwrap()), "{ip} should be blocked");
        }
        for ip in ["203.0.113.7", "8.8.8.8", "2606:4700::1111"] {
            assert!(!is_private(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }

    #[tokio::test]
    async fn literal_private_hosts_fail_without_a_lookup() {
        assert_eq!(
            check(&normalize("http://127.0.0.1/feed.ics").unwrap()).await,
            Err(BLOCKED)
        );
        assert_eq!(check(&normalize("http://[::1]/feed.ics").unwrap()).await, Err(BLOCKED));
        assert_eq!(
            check(&normalize("http://localhost/feed.ics").unwrap()).await,
            Err(BLOCKED)
        );
        assert_eq!(check(&normalize("https://203.0.113.7/feed.ics").unwrap()).await, Ok(()));
    }
}
