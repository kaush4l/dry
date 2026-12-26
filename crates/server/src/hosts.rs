//! Hosts: the server answers only to its own names. A request says which
//! host it means to reach (its `Host` header); one that names any other is
//! refused before a route is even looked up. A request may name a host in
//! its first line too (`GET https://name:8443/… HTTP/1.1`, and it is where
//! HTTP/2 would carry it, which this server does not speak today): that
//! one is held to the same rule, so the two cannot disagree.
//!
//! ```text
//!   a page of evil.example, whose name now points at this Mac (DNS rebinding)
//!        │  the browser sends  Host: evil.example:8443
//!        ▼
//!   own(host, port, name, is_ours) ──► 403 host_refused      no route, no token, no body is read
//!
//!   the phone sends  Host: studio.local:8443  or  192.168.1.20:8443 ──► passes, and the guard goes on
//! ```
//!
//! | a host that passes                       | why it is this server's own |
//! |------------------------------------------|-----------------------------|
//! | `localhost:<port>`, `127.0.0.1:<port>`   | this machine, to itself |
//! | `<an address of this machine>:<port>`    | an address it listens on: the home network's, a second network's |
//! | `<its name>.local:<port>`                | the name the home network knows it by, which the QR link carries |
//! | `<DRY_NAME>:<port>`                      | the same, where the system is not asked for a name (`names.rs`) |
//! | `<DRY_FRONT>`, at port 443               | a proxy in front, which has a certificate that browsers know (`names.rs`) |
//!
//! The port is the one the server listens on; a host with no port means
//! 443, as a browser leaves that one out. Names are compared case aside.
//!
//! A request that names no host at all passes: every browser names one, so
//! such a request is no page, and what is not a page cannot be renamed to
//! point here. It is still nobody until it shows a token (`guard.rs`). The
//! same reasoning lets a request with no `Origin` pass the `Origin` rule.
//!
//! Whether an address is this machine's is asked of the system, by trying
//! to bind a socket to it (`is_ours`): the server listens on every address
//! the machine has, and they come and go with its networks. Nothing is
//! sent, and no list is kept that could be out of date.
//!
//! `own` decides and does nothing: the host, the port, the name and the
//! address test are given, so each rule is tested without a server.

use crate::routes::problem_response;
use crate::shared::Shared;
use actix_web::body::{BoxBody, MessageBody};
use actix_web::dev::{ServiceRequest, ServiceResponse};
use actix_web::http::header::HOST;
use actix_web::middleware::Next;
use actix_web::web::Data;
use actix_web::{Error, HttpRequest};
use dry_core::remote::{Code, Problem};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};

/// The port a host means when it names none: the one of `https`.
pub const HTTPS: u16 = 443;

/// `Ok` when `host` is one of this server's own names for itself: it
/// listens on `port`, the home network knows it as `name` (`studio.local`),
/// and `is_ours` says whether an address is this machine's.
pub fn own(host: &str, port: u16, name: Option<&str>, is_ours: impl Fn(IpAddr) -> bool) -> Result<(), Problem> {
    let refused = || Problem::new(Code::HostRefused, format!("{host} is not a name of this server, so nothing is answered. Reach it by its own address, as its pairing link has it."));
    let (named, at) = parts(host).ok_or_else(refused)?;
    // A server that does not listen yet has no port, and so no name.
    if port == 0 || at != port {
        return Err(refused());
    }
    let ours = match named {
        Named::Address(address) => address.is_loopback() || (!address.is_unspecified() && is_ours(address)),
        Named::Name(word) => word.eq_ignore_ascii_case("localhost") || name.is_some_and(|name| word.eq_ignore_ascii_case(name)),
    };
    if ours { Ok(()) } else { Err(refused()) }
}

/// Whether `host` is the name of the proxy in front of this server, at the
/// port of `https`: that proxy passes the name on as the browser sent it.
fn is_front(host: &str, front: Option<&str>) -> bool {
    let Some(front) = front else { return false };
    parts(host).is_some_and(|(named, port)| port == HTTPS && matches!(named, Named::Name(word) if word.eq_ignore_ascii_case(front)))
}

/// What a host names, beside its port.
#[derive(Debug, PartialEq)]
enum Named<'a> {
    Address(IpAddr),
    Name(&'a str),
}

/// A host split into what it names and its port; `None` when it is not
/// written as a host is (`a:b:c`, an empty name, a port that is no number).
fn parts(host: &str) -> Option<(Named<'_>, u16)> {
    // An IPv6 address stands in brackets, since it has colons of its own.
    if let Some(rest) = host.strip_prefix('[') {
        let (address, after) = rest.split_once(']')?;
        let address: Ipv6Addr = address.parse().ok()?;
        return Some((Named::Address(IpAddr::V6(address)), port_after(after)?));
    }
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, port.parse::<u16>().ok()?),
        None => (host, HTTPS),
    };
    if name.is_empty() {
        return None;
    }
    match name.parse::<Ipv4Addr>() {
        Ok(address) => Some((Named::Address(IpAddr::V4(address)), port)),
        Err(_) => Some((Named::Name(name), port)),
    }
}

/// The port written after an address in brackets: `:8443`, or nothing.
fn port_after(after: &str) -> Option<u16> {
    match after.strip_prefix(':') {
        Some(port) => port.parse().ok(),
        None => after.is_empty().then_some(HTTPS),
    }
}

/// Whether `address` is one of this machine's own, asked of the system: a
/// socket binds only to an address the machine has. Nothing is sent, and
/// the socket is closed at once.
pub fn is_ours(address: IpAddr) -> bool {
    UdpSocket::bind((address, 0)).is_ok()
}

/// The hosts a request names: its `Host` header, and the host in its own
/// first line when it has one there. Mostly one.
pub fn named(request: &HttpRequest) -> Vec<&str> {
    let header = request.headers().get(HOST).and_then(|value| value.to_str().ok());
    let in_the_line = request.uri().authority().map(|authority| authority.as_str());
    // (`flatten`: the ones that are there.)
    [header, in_the_line].into_iter().flatten().collect()
}

/// The host a request names, for the rules that compare it (`guard.rs`):
/// its `Host` header, or without one the host in its first line.
pub fn host_of(request: &HttpRequest) -> Option<&str> {
    named(request).into_iter().next()
}

/// Refused unless every host this request names is this server's own.
pub fn check(request: &HttpRequest, shared: &Shared) -> Result<(), Problem> {
    for host in named(request) {
        if !is_front(host, shared.front()) {
            own(host, shared.port(), shared.named(), is_ours)?;
        }
    }
    Ok(())
}

/// The check, around every route: what `lib.rs` wraps the server's app
/// with, so a request that names another host reaches nothing.
// (`Next`: the rest of the app; calling it lets the request go on.
// `BoxBody`: an answer's body of any kind, the refusal made here or the
// route's own, a stream too.)
pub async fn only_own_names(request: ServiceRequest, next: Next<impl MessageBody + 'static>) -> Result<ServiceResponse<BoxBody>, Error> {
    let refused = match request.app_data::<Data<Shared>>() {
        Some(shared) => check(request.request(), shared).err(),
        // An app given nothing to share has no names: nothing passes.
        None => Some(Problem::new(Code::Internal, "The server was started without what its routes share.")),
    };
    if let Some(problem) = refused {
        return Ok(request.into_response(problem_response(problem)));
    }
    Ok(next.call(request).await?.map_into_boxed_body())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server on port 8443 that the home network knows as
    /// `studio.local`, on a machine whose one address there is 192.168.1.20.
    fn passes(host: &str) -> bool {
        let lan: IpAddr = "192.168.1.20".parse().unwrap();
        own(host, 8443, Some("studio.local"), |address| address == lan).is_ok()
    }

    #[test]
    fn this_machine_to_itself_passes_by_name_and_by_address() {
        assert!(passes("localhost:8443"));
        assert!(passes("LOCALHOST:8443"), "names are compared case aside");
        assert!(passes("127.0.0.1:8443"));
        assert!(passes("[::1]:8443"));
    }

    #[test]
    fn an_address_of_this_machine_passes_and_another_machines_does_not() {
        assert!(passes("192.168.1.20:8443"));
        assert!(!passes("192.168.1.99:8443"), "another machine's address");
        assert!(!passes("8.8.8.8:8443"));
        // Every address at once is no name of anything.
        assert!(!passes("0.0.0.0:8443"));
        assert!(!passes("[::]:8443"));
    }

    #[test]
    fn the_local_name_passes_and_only_when_the_server_has_one() {
        assert!(passes("studio.local:8443"));
        assert!(passes("Studio.Local:8443"));
        assert!(!passes("other.local:8443"));
        assert!(!passes("studio.local.evil.example:8443"));
        assert!(own("studio.local:8443", 8443, None, |_| false).is_err(), "a server with no name has none to pass");
    }

    #[test]
    fn the_name_of_a_proxy_in_front_passes_at_the_port_of_https_alone() {
        assert!(is_front("den.example.ts.net", Some("Den.example.ts.net")));
        assert!(is_front("den.example.ts.net:443", Some("den.example.ts.net")));
        assert!(!is_front("den.example.ts.net:8443", Some("den.example.ts.net")));
        assert!(!is_front("evil.example", Some("den.example.ts.net")));
        assert!(!is_front("den.example.ts.net", None));
    }

    #[test]
    fn a_foreign_host_is_refused_with_its_own_code_and_a_sentence_that_names_it() {
        let refused = own("evil.example:8443", 8443, Some("studio.local"), |_| true).unwrap_err();
        assert_eq!((refused.code, refused.code.status()), (Code::HostRefused, 403));
        assert_eq!(refused.error, "evil.example:8443 is not a name of this server, so nothing is answered. Reach it by its own address, as its pairing link has it.");
        for foreign in ["evil.example", "evil.example:8443", "localhost.evil.example:8443", "127.0.0.1.evil.example:8443", "studio:8443", "local:8443"] {
            assert!(!passes(foreign), "{foreign}");
        }
    }

    #[test]
    fn another_port_is_another_server() {
        for other in ["localhost:9000", "127.0.0.1:9000", "192.168.1.20:443", "studio.local:80", "[::1]:9000"] {
            assert!(!passes(other), "{other}");
        }
        // No port named means 443: this server's own only when it listens there.
        assert!(!passes("localhost"));
        assert!(own("localhost", 443, None, |_| false).is_ok());
        assert!(own("[::1]", 443, None, |_| false).is_ok());
        assert!(own("studio.local", 443, Some("studio.local"), |_| false).is_ok());
    }

    #[test]
    fn a_server_that_does_not_listen_yet_has_no_name() {
        assert!(own("localhost:0", 0, None, |_| true).is_err());
        assert!(own("127.0.0.1:8443", 0, None, |_| true).is_err());
    }

    #[test]
    fn what_is_not_written_as_a_host_is_refused() {
        for odd in ["", ":8443", "localhost:", "localhost:port", "localhost:8443:1", "[::1", "[::1]8443", "[nope]:8443", "localhost:99999", "user@localhost:8443 "] {
            assert!(!passes(odd), "{odd:?}");
        }
    }

    #[test]
    fn the_system_says_which_addresses_are_this_machines() {
        assert!(is_ours("127.0.0.1".parse().unwrap()));
        // 192.0.2.1 is kept for documentation: no machine has it.
        assert!(!is_ours("192.0.2.1".parse().unwrap()));
        if let Some(lan) = crate::lan_address() {
            assert!(is_ours(IpAddr::V4(lan)), "the home network's address is this machine's");
        }
    }
}
