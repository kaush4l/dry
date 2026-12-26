//! The guard: who may come in. Three checks, made before a route does
//! anything:
//!
//! | check         | refuses                                          | with |
//! |---------------|--------------------------------------------------|------|
//! | `same_origin` | a page of another site in a browser (it sends an `Origin` that is not this server) | `403 origin_refused` |
//! | `device`      | a request without a token, or with one no paired device holds | `401 not_paired` |
//! | `local`       | every request but one from a program on this machine that holds the host's own token (`local.rs`): any page (`403 origin_refused`), any device, paired or not (`401 not_paired`) | |
//!
//! `caller` is for the routes both may use, a paired device and a local
//! program: it says which of the two asks (`Caller`), so the route can ask
//! a device for the person's switch and a local program for none. A local
//! program is the person at this machine; a device is never taken for one,
//! whatever it sends.
//!
//! `local` has no code of its own yet: `not_paired` is the nearest there
//! is (no credential that counts was sent), and its sentence says what is
//! really asked for.
//!
//! The token is read only from the `Authorization` header, never from a
//! link or a cookie, and only its hash is looked up: the server compares
//! hashes, never tokens.
//!
//! A request with no `Origin` (curl, the native app) passes the first
//! check: only browsers send one, and a page of our own sends exactly
//! `https://` and the address it reached.
//!
//! What the `Origin` rule does not cover: a page that renames its own site
//! to point at this server (DNS rebinding) sends a `Host` and an `Origin`
//! of that same name, and passes. That is safe while no credential rides
//! along by itself (no cookies: a token is only ever in a header a page
//! must write), and the certificate is not valid for that name anyway.
//! The server itself answers no such request: one that names a host which
//! is not the server's own is refused before any route, and so before any
//! check here (`hosts.rs`, `403 host_refused`). The rules here are kept as
//! they were, each whole by itself.
//!
//! The host a request names is its `Host` header, or, without one, the
//! host in its first line (`hosts::host_of`).
//!
//! The server's own page (`static_files.rs`: the app's browser build, which
//! a phone opens from the QR picture) is a page like any other here. Its
//! requests carry `Origin: https://<the name it was opened by>`, which is
//! the `Host` they reach, so the first check passes; then it is the paired
//! device whose token it sends, or nobody. It is never a local program:
//! `local.rs` refuses every request that has an `Origin` at all, so a
//! script in that page cannot use the host's own token even if it had it,
//! not even from a browser on this very machine.

use crate::devices::{Device, Devices};
use crate::hosts::host_of;
use crate::local::{Asked, PASSED_ON};
use crate::pairing::hash;
use crate::shared::Shared;
use actix_web::HttpRequest;
use actix_web::http::header::{AUTHORIZATION, ORIGIN};
use dry_core::remote::{Code, Problem};

/// Who a request comes from, on a route a paired device and a local
/// program may both use.
#[derive(Clone, Debug, PartialEq)]
pub enum Caller {
    /// A program on this machine that holds the host's own token: the
    /// person, by another program of theirs.
    Local,
    /// A paired device.
    Device(Device),
}

impl Caller {
    pub fn is_local(&self) -> bool {
        matches!(self, Caller::Local)
    }
}

/// Who a request comes from: a local program (the rules of
/// `local.rs`), else a paired device (both checks of `device`), else refused.
pub fn caller(request: &HttpRequest, shared: &Shared) -> Result<Caller, Problem> {
    if is_local(request, shared) {
        return Ok(Caller::Local);
    }
    device(request, shared.devices.as_ref()).map(Caller::Device)
}

/// The device a request comes from, after both checks.
pub fn device(request: &HttpRequest, devices: &dyn Devices) -> Result<Device, Problem> {
    origin(request)?;
    let refused = || Problem::new(Code::NotPaired, "This device is not paired with the server. Pair it with the code the server shows.");
    let Some(token) = bearer(header(request, AUTHORIZATION.as_str())) else {
        return Err(refused());
    };
    devices.find(&hash(token)).ok_or_else(refused)
}

/// The paired device whose token a request carries, if it carries one:
/// no check is made, and nothing is refused. For the one route that
/// answers without a token, but says whether one was sent, and to a
/// paired device what that device may do.
pub fn known(request: &HttpRequest, devices: &dyn Devices) -> Option<Device> {
    devices.find(&hash(bearer(header(request, AUTHORIZATION.as_str()))?))
}

/// Whether a request comes from a program on this machine that holds the
/// host's own token: the rules of `local.rs`, on this request's parts.
pub fn is_local(request: &HttpRequest, shared: &Shared) -> bool {
    let asked = Asked {
        // (The address the connection itself came from, never one a header claims.)
        peer: request.peer_addr().map(|peer| peer.ip()),
        is_passed_on: PASSED_ON.iter().any(|name| request.headers().contains_key(*name)),
        host: host_of(request),
        origin: header(request, ORIGIN.as_str()),
        token: bearer(header(request, AUTHORIZATION.as_str())),
    };
    shared.is_local(&asked)
}

/// The third check, for the routes only a local program may use.
pub fn local(request: &HttpRequest, shared: &Shared) -> Result<(), Problem> {
    if is_local(request, shared) {
        return Ok(());
    }
    if let Some(origin) = header(request, ORIGIN.as_str()) {
        return Err(Problem::new(Code::OriginRefused, format!("A page of {origin} may not ask this of the server: no page may.")));
    }
    Err(Problem::new(Code::NotPaired, "Only a program on the server's own machine, run by the user who runs the server, may ask this: it sends the token from the host's own file."))
}

/// The first check alone, for the routes that need no token.
pub fn origin(request: &HttpRequest) -> Result<(), Problem> {
    same_origin(header(request, ORIGIN.as_str()), host_of(request))
}

/// The `Origin` rule. No `Origin`: not a page in a browser, so it passes.
/// Otherwise it must be exactly `https://` and the `Host` the request
/// reached (case aside, as host names are).
pub fn same_origin(origin: Option<&str>, host: Option<&str>) -> Result<(), Problem> {
    let Some(origin) = origin else {
        return Ok(());
    };
    let refused = Problem::new(Code::OriginRefused, format!("A page of {origin} may not use this server."));
    let Some(host) = host else {
        return Err(refused);
    };
    if origin.eq_ignore_ascii_case(&format!("https://{host}")) {
        return Ok(());
    }
    Err(refused)
}

/// The token in an `Authorization: Bearer <token>` value, if it is one.
fn bearer(value: Option<&str>) -> Option<&str> {
    // (`?` on an `Option`: when there is no value, give back `None` at once.)
    let (kind, token) = value?.trim().split_once(' ')?;
    if !kind.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    Some(token)
}

/// A header's value as text; `None` when it is missing or not plain text.
// (`'a`: the text given back borrows from the request, so it lives no
// longer than the request does.)
fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
    request.headers().get(name)?.to_str().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_without_an_origin_passes() {
        assert_eq!(same_origin(None, Some("192.168.1.20:8443")), Ok(()));
        assert_eq!(same_origin(None, None), Ok(()));
    }

    #[test]
    fn a_page_of_this_server_passes() {
        assert_eq!(same_origin(Some("https://192.168.1.20:8443"), Some("192.168.1.20:8443")), Ok(()));
        assert_eq!(same_origin(Some("https://LOCALHOST:8443"), Some("localhost:8443")), Ok(()));
    }

    #[test]
    fn a_page_of_another_site_is_refused() {
        let refused = same_origin(Some("https://evil.example"), Some("192.168.1.20:8443")).unwrap_err();
        assert_eq!(refused.code, Code::OriginRefused);
        assert!(refused.error.contains("evil.example"), "{}", refused.error);
    }

    #[test]
    fn plain_http_another_port_or_no_host_is_refused() {
        let host = Some("192.168.1.20:8443");
        assert!(same_origin(Some("http://192.168.1.20:8443"), host).is_err());
        assert!(same_origin(Some("https://192.168.1.20:9000"), host).is_err());
        assert!(same_origin(Some("null"), host).is_err());
        assert!(same_origin(Some("https://192.168.1.20:8443"), None).is_err());
    }

    #[test]
    fn a_host_and_origin_of_another_name_pass_the_origin_rule() {
        // DNS rebinding: the rule cannot tell, as the module comment says.
        assert_eq!(same_origin(Some("https://evil.example:8443"), Some("evil.example:8443")), Ok(()));
    }

    use crate::devices::MemoryDevices;
    use crate::pairing::hash;
    use actix_web::test::TestRequest;
    use dry_core::instances::fixture::{Still, asking};
    use std::sync::Arc;

    const TOKEN: &str = "token-of-d1";
    const LOCAL: &str = "the-hosts-own-token";

    /// A server on port 8443, known as `studio.local`, with the device
    /// `d1` paired, that lets in a program on this machine holding `LOCAL`.
    fn server() -> Shared {
        let devices = Arc::new(MemoryDevices::new());
        devices.add(Device { id: "d1".into(), name: "phone".into(), hash: hash(TOKEN), paired: 1, seen: 1, remote: true, grant: None }).unwrap();
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![asking()])), devices, Arc::new(crate::Fixed { may_start: false }));
        let shared = shared.reached_locally(Some(crate::Local::of(LOCAL))).known_as(Some("studio.local".into()));
        shared.listens_on(8443);
        shared
    }

    /// A request from this machine to itself, with a token.
    fn from_here(token: &str) -> TestRequest {
        TestRequest::post().peer_addr("127.0.0.1:50000".parse().unwrap()).insert_header(("host", "127.0.0.1:8443")).insert_header(("authorization", format!("Bearer {token}")))
    }

    #[test]
    fn a_request_with_this_servers_own_origin_and_the_local_token_is_still_not_local() {
        let shared = server();
        // Without an `Origin` it is the local program it says it is.
        let program = from_here(LOCAL).to_http_request();
        assert_eq!(caller(&program, &shared), Ok(Caller::Local));
        assert_eq!(local(&program, &shared), Ok(()));
        // The server's own page, opened on this very machine, holding the
        // host's token: it passes the `Origin` rule, and is nobody.
        for own in ["https://127.0.0.1:8443", "https://localhost:8443", "HTTPS://127.0.0.1:8443"] {
            let host = own.to_ascii_lowercase().replace("https://", "");
            let page = from_here(LOCAL).insert_header(("host", host)).insert_header(("origin", own)).to_http_request();
            assert_eq!(origin(&page), Ok(()), "{own}: a page of this server passes the first check");
            assert!(!is_local(&page, &shared), "{own}");
            assert_eq!(caller(&page, &shared).unwrap_err().code, Code::NotPaired, "{own}: the host's token is no device's");
            let refused = local(&page, &shared).unwrap_err();
            assert_eq!(refused.code, Code::OriginRefused, "{own}");
            assert!(refused.error.ends_with("may not ask this of the server: no page may."), "{}", refused.error);
        }
    }

    /// Behind a proxy on this machine every request comes from 127.0.0.1, and may name any host.
    #[test]
    fn what_a_proxy_passes_on_is_never_local() {
        let shared = server().behind(Some("den.example.ts.net".into()));
        assert!(is_local(&from_here(LOCAL).to_http_request(), &shared));
        for (name, said) in [("X-Forwarded-For", "100.64.0.9"), ("Forwarded", "for=100.64.0.9"), ("X-Forwarded-Host", "127.0.0.1:8443"), ("X-Real-IP", "127.0.0.1")] {
            let passed_on = from_here(LOCAL).insert_header((name, said)).to_http_request();
            assert_eq!(caller(&passed_on, &shared).unwrap_err().code, Code::NotPaired, "{name}");
        }
    }

    #[test]
    fn a_page_of_this_server_with_a_paired_devices_token_is_that_device() {
        let shared = server();
        // The phone, on the home network, in the page it opened by the Mac's name.
        let phone = |origin: &str| {
            let request = TestRequest::post().peer_addr("192.168.1.30:50000".parse().unwrap()).insert_header(("host", "studio.local:8443"));
            request.insert_header(("origin", origin)).insert_header(("authorization", format!("Bearer {TOKEN}"))).to_http_request()
        };
        let page = phone("https://studio.local:8443");
        let Ok(Caller::Device(device)) = caller(&page, &shared) else { panic!("the page is its paired device") };
        assert_eq!((device.id.as_str(), device.remote), ("d1", true));
        assert!(!is_local(&page, &shared));
        assert_eq!(local(&page, &shared).unwrap_err().code, Code::OriginRefused, "a device's page asks nothing only a local program may");
        // The same page on the Mac's own browser is the device too, never local.
        let on_the_mac = from_here(TOKEN).insert_header(("origin", "https://127.0.0.1:8443")).to_http_request();
        assert!(matches!(caller(&on_the_mac, &shared), Ok(Caller::Device(_))));
        // A page of any other site, with the same token, is refused.
        for foreign in ["https://evil.example", "https://studio.local:9000", "http://studio.local:8443", "null"] {
            assert_eq!(caller(&phone(foreign), &shared).unwrap_err().code, Code::OriginRefused, "{foreign}");
        }
        // And the page without a token it was given is nobody.
        let unpaired = TestRequest::post().insert_header(("host", "studio.local:8443")).insert_header(("origin", "https://studio.local:8443")).to_http_request();
        assert_eq!(caller(&unpaired, &shared).unwrap_err().code, Code::NotPaired);
    }

    #[test]
    fn only_a_bearer_value_gives_a_token() {
        assert_eq!(bearer(Some("Bearer abc")), Some("abc"));
        assert_eq!(bearer(Some("bearer  abc ")), Some("abc"));
        assert_eq!(bearer(Some("Basic abc")), None);
        assert_eq!(bearer(Some("Bearer ")), None);
        assert_eq!(bearer(Some("abc")), None);
        assert_eq!(bearer(None), None);
    }
}
