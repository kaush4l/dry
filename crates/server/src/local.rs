//! Local: the one caller that needs no pairing. A program on this very
//! machine, run by the same user as the host (its command line, a second
//! window), proves it by a token only that user can read.
//!
//! ```text
//!   the host starts ── Local::make ──► the token ──► state/host.json   (the app writes it; only its user reads it)
//!                                  └─► its hash  ──► kept here, in memory
//!
//!   a program here ── reads host.json ── TLS to 127.0.0.1, the key pinned ──┐
//!                         Authorization: Bearer <token>                     ▼
//!                                                              is_local(asked, port, local)
//! ```
//!
//! A request is local only when all five hold:
//!
//! | what must hold                                         | whom it keeps out |
//! |--------------------------------------------------------|-------------------|
//! | its peer address is this machine's own (loopback)      | every other machine, a paired device too, but for one that comes through a proxy here |
//! | it does not say that it was passed on (`PASSED_ON`)    | what a proxy in front brings from elsewhere (`DRY_FRONT`), whatever `Host` it names: such a one writes down whom it speaks for |
//! | its `Host` is `127.0.0.1:<port>` or `localhost:<port>` | a page whose site was renamed to point here (DNS rebinding) |
//! | it has no `Origin` at all                              | every page in a browser, this server's own too: a browser adds `Origin` to each POST, and a page cannot take it off |
//! | its token's hash is the one kept                       | every program that cannot read the host's file: another user's, a page's |
//!
//! The token is made new each time a host starts, so one read from an old
//! file lets nobody in. Like a device's token it travels only in the
//! `Authorization` header, and only its hash is kept and compared.
//!
//! Everything here decides and does nothing: the request's parts are given
//! (`Asked`), so each rule is tested without a server.

use crate::pairing;
use crate::shared::random;
use std::fmt;
use std::net::IpAddr;

/// What the server keeps of the local token: its hash.
#[derive(Clone, PartialEq)]
pub struct Local {
    hash: String,
}

/// Printed without the hash: nothing of a credential belongs in a log.
impl fmt::Debug for Local {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Local {{ hash: (not shown) }}")
    }
}

impl Local {
    /// A new token from the system's random bytes (the source pairing codes
    /// and device tokens come from), and what the server keeps of it. The
    /// token is for the host's own file; it is given once, here.
    pub fn make() -> Result<(String, Local), String> {
        let bytes = random::<32>().map_err(|problem| problem.error)?;
        let (token, hash) = pairing::token(bytes);
        Ok((token, Local { hash }))
    }

    /// What is kept for a token already made. For tests, which choose theirs.
    #[cfg(test)]
    pub fn of(token: &str) -> Local {
        Local { hash: pairing::hash(token) }
    }
}

/// What a proxy adds to a request it passes on. None of it lets anybody in: it is said by whoever sends the request.
pub const PASSED_ON: [&str; 4] = ["forwarded", "x-forwarded-for", "x-forwarded-host", "x-real-ip"];

/// The parts of one request that say whether it is local.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// The address the connection came from; `None` when it is not known.
    pub peer: Option<IpAddr>,
    /// Whether it has a header of `PASSED_ON`.
    pub is_passed_on: bool,
    /// The name and port the request says it reached (`Host`).
    pub host: Option<&'a str>,
    /// The page that sent it, when a browser did (`Origin`).
    pub origin: Option<&'a str>,
    /// The token in its `Authorization: Bearer` header.
    pub token: Option<&'a str>,
}

/// Whether a request is local, for a server listening on `port` and
/// keeping `local`. The five rules of the table above, all of them.
pub fn is_local(asked: &Asked<'_>, port: u16, local: &Local) -> bool {
    // A server that does not know its port yet has no `Host` to expect.
    if port == 0 || asked.origin.is_some() || asked.is_passed_on {
        return false;
    }
    // (`is_some_and`: there is one, and it passes the test.)
    let from_here = asked.peer.is_some_and(|peer| peer.is_loopback());
    let reached_here = asked.host.is_some_and(|host| host.eq_ignore_ascii_case(&format!("127.0.0.1:{port}")) || host.eq_ignore_ascii_case(&format!("localhost:{port}")));
    // (An ordinary compare of two hashes: how long it takes says nothing
    // about the token, which is 32 random bytes nobody can guess towards.)
    let holds_the_token = asked.token.is_some_and(|token| pairing::hash(token) == local.hash);
    from_here && reached_here && holds_the_token
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    const TOKEN: &str = "the-hosts-own-token";

    /// A request with all five rules kept, for a server on port 8443.
    fn local_one() -> Asked<'static> {
        Asked { peer: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)), is_passed_on: false, host: Some("127.0.0.1:8443"), origin: None, token: Some(TOKEN) }
    }

    fn is(asked: Asked<'_>) -> bool {
        is_local(&asked, 8443, &Local::of(TOKEN))
    }

    #[test]
    fn a_request_from_this_machine_to_its_own_name_with_the_token_and_no_origin_is_local() {
        assert!(is(local_one()));
        assert!(is(Asked { host: Some("localhost:8443"), ..local_one() }));
        assert!(is(Asked { host: Some("LOCALHOST:8443"), ..local_one() }), "host names are compared case aside");
        assert!(is(Asked { peer: Some(IpAddr::V6(Ipv6Addr::LOCALHOST)), ..local_one() }));
    }

    #[test]
    fn a_request_from_another_machine_is_not_local() {
        assert!(!is(Asked { peer: Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30))), ..local_one() }));
        assert!(!is(Asked { peer: None, ..local_one() }), "an address that is not known is not this machine's");
    }

    #[test]
    fn a_request_that_reached_another_name_or_port_is_not_local() {
        assert!(!is(Asked { host: Some("evil.example:8443"), ..local_one() }));
        assert!(!is(Asked { host: Some("127.0.0.1:9000"), ..local_one() }));
        assert!(!is(Asked { host: Some("127.0.0.1"), ..local_one() }));
        assert!(!is(Asked { host: Some("192.168.1.20:8443"), ..local_one() }), "this machine's home-network name is not its own name");
        assert!(!is(Asked { host: None, ..local_one() }));
    }

    #[test]
    fn a_request_with_an_origin_is_never_local_whatever_else_it_carries() {
        assert!(!is(Asked { origin: Some("https://evil.example"), ..local_one() }));
        // Not even a page of this very server, at its own address.
        assert!(!is(Asked { origin: Some("https://127.0.0.1:8443"), ..local_one() }));
        assert!(!is(Asked { origin: Some("null"), ..local_one() }));
        assert!(!is(Asked { origin: Some(""), ..local_one() }));
    }

    #[test]
    fn a_request_without_the_token_or_with_another_is_not_local() {
        assert!(!is(Asked { token: None, ..local_one() }));
        assert!(!is(Asked { token: Some("another-token"), ..local_one() }));
        // The hash is what the server keeps; it opens nothing when sent.
        let hash = pairing::hash(TOKEN);
        assert!(!is(Asked { token: Some(&hash), ..local_one() }));
    }

    #[test]
    fn a_server_that_does_not_know_its_port_calls_nobody_local() {
        assert!(!is_local(&Asked { host: Some("127.0.0.1:0"), ..local_one() }, 0, &Local::of(TOKEN)));
    }

    #[test]
    fn a_token_made_is_new_each_time_and_its_keeper_is_never_printed() {
        let (first, kept) = Local::make().unwrap();
        let (second, _) = Local::make().unwrap();
        assert_eq!(first.len(), 64);
        assert_ne!(first, second);
        assert!(is_local(&Asked { token: Some(&first), ..local_one() }, 8443, &kept));
        assert!(!is_local(&Asked { token: Some(&second), ..local_one() }, 8443, &kept));
        let printed = format!("{kept:?}");
        assert!(!printed.contains(&first) && !printed.contains(&pairing::hash(&first)), "{printed}");
    }
}
