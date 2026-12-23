//! Connecting: an HTTP client (a `ureq::Agent`) whose TLS checks the
//! server's key with our own verifier (`pinned.rs`) instead of the usual
//! list of well-known authorities.
//!
//! ureq has no setting for "use this verifier". It does let a program
//! build its own chain of connectors, each one handing its connection to
//! the next:
//!
//! ```text
//!   ()  ──►  TcpConnector  ──►  PinnedTls  ──►  the agent sends HTTP over it
//!            opens a socket      wraps it in TLS, checked by Pinned or Learn
//! ```
//!
//! `PinnedTls` and `TlsTransport` below copy the pattern of ureq's own
//! rustls connector (`src/tls/rustls.rs` in ureq 3.6), cut down to what a
//! client of one server needs.
//!
//! **This leans on a part of ureq that may change between versions.** The
//! connector types live in `ureq::unversioned`, which ureq does not promise
//! to keep the same across minor releases. A ureq update that fails to
//! build here is the reason; this file is the one place to change.
//!
//! Every agent made here:
//!
//! | setting                 | why |
//! |-------------------------|-----|
//! | only `https`            | the token must never travel in plain text |
//! | no redirects            | a redirect must never carry the token to another place |
//! | 4xx and 5xx are answers | the server's refusal (`Problem`) is in the body, and is read |
//! | 45 s per read           | the server pings every 15 s; three missed pings mean the link is dead |
//! | 10 s to connect         | an address where nothing answers is said soon |
//! | no proxy                | the server is on the home network, reached directly |
//!
//! The two time limits are on the link to the server, never on a model
//! call: the server does the model calls, and those have no time limit.
//!
//! (Java: as building an `SSLContext` with a custom `TrustManager` and
//! handing it to an HTTP client, here through the client's plug-in point.)

use crate::pinned::{Learn, Pinned};
use dry_core::remote::Pin;
use rustls::client::danger::ServerCertVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::ServerName;
use rustls::{CertificateError, ClientConfig, ClientConnection, StreamOwned};
use std::fmt;
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;
use ureq::Agent;
use ureq::config::Config;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, TcpConnector, Transport, TransportAdapter};

/// The longest a read may wait: three of the server's 15-second pings.
pub const MOST_QUIET: Duration = Duration::from_secs(45);

/// The longest a connection may take to open.
pub const MOST_CONNECTING: Duration = Duration::from_secs(10);

/// What a client says when the server's key is not the pinned one.
pub const KEY_DIFFERS: &str = "This is not the server you paired with: its key differs. If that server was made new, pair again.";

/// An agent that talks only to the server holding the key with this pin.
pub fn pinned_agent(pin: Pin) -> Result<Agent, String> {
    let provider = ring_provider();
    let verifier = Arc::new(Pinned::new(pin, provider.clone()));
    agent(verifier, provider)
}

/// An agent that accepts the first server key it meets and learns its
/// pin, with the `Learn` to read the pin from afterwards.
pub fn learning_agent() -> Result<(Agent, Arc<Learn>), String> {
    let provider = ring_provider();
    let learn = Arc::new(Learn::new(provider.clone()));
    let agent = agent(learn.clone(), provider)?;
    Ok((agent, learn))
}

/// The crypto rustls uses here: ring's, the only crypto backend in this
/// build. It is named, not left to rustls to find, so that a second one
/// arriving with some later dependency cannot change what is used.
// (`allow(deprecated)`: rustls 0.23.48 marks ring's set as old because it
// lacks the post-quantum key exchange. ring is the backend this project
// chose, as the server's `identity.rs` says too.)
#[allow(deprecated)]
pub fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// An agent whose TLS is checked by this verifier, with the settings in
/// the table above.
// (`Arc<dyn ServerCertVerifier>`: any class implementing rustls's
// `ServerCertVerifier` interface, shared.)
fn agent(verifier: Arc<dyn ServerCertVerifier>, provider: Arc<CryptoProvider>) -> Result<Agent, String> {
    let tls = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|problem| format!("The client's TLS settings could not be made: {problem}"))?
        // (`dangerous()`: rustls's name for "I check the certificate myself".
        // `Pinned` and `Learn` are that check; see `pinned.rs`.)
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let config = Config::builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_per_read(Some(MOST_QUIET))
        .timeout_connect(Some(MOST_CONNECTING))
        .proxy(None)
        .build();
    // (`()` is "nothing yet": the start of the chain, as an empty builder.
    // Each `.chain` adds the next connector, which gets what the one before made.)
    let connector = ().chain(TcpConnector::default()).chain(PinnedTls { tls: Arc::new(tls) });
    Ok(Agent::with_parts(config, connector, DefaultResolver::default()))
}

// How ureq uses the two parts below (Java: a socket factory, and the
// socket it makes):
//
//   connect()           once per new connection: take the TCP socket the
//                       step before opened, do the TLS handshake (`Pinned`
//                       or `Learn` decides here), and hand back a
//                       `TlsTransport`. `Ok(None)` would mean "not mine";
//                       we never say it.
//   transmit_output(n)  ureq has already written n bytes into
//                       `buffers().output()`; we send them through TLS.
//   await_input()       ureq wants more bytes: we read from TLS straight
//                       into `buffers().input_append_buf()` and tell it how
//                       many came.
//   is_open()           asked before a connection is used again.

/// The connector that wraps a socket in TLS with our settings.
struct PinnedTls {
    tls: Arc<ClientConfig>,
}

/// A TLS connection over the socket below it: what the agent reads and writes.
struct TlsTransport {
    /// Where the agent puts the bytes it sends and finds the bytes it receives.
    buffers: LazyBuffers,
    /// The TLS state and the socket under it, read and written as one stream.
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

// (`impl<In: Transport>`: this connector takes whatever the connector before
// it made, here the TCP socket. ureq asks each connector in the chain in turn.)
impl<In: Transport> Connector<In> for PinnedTls {
    // (`type Out`: the class this connector produces.)
    type Out = TlsTransport;

    fn connect(&self, details: &ConnectionDetails, below: Option<In>) -> Result<Option<TlsTransport>, ureq::Error> {
        if !details.needs_tls() {
            return Err(ureq::Error::Tls("A server is reached only over https."));
        }
        let Some(socket) = below else {
            return Err(ureq::Error::Tls("No connection was opened to wrap in TLS."));
        };
        let name = server_name(details)?;
        // (`?` here also turns rustls's error into ureq's, through a
        // conversion ureq defines; the same for std's I/O errors below.)
        let mut connection = ClientConnection::new(self.tls.clone(), name)?;
        // (`TransportAdapter`: ureq's wrapper that lets a transport be read
        // and written as a plain `std::io` stream, which rustls needs.)
        let mut adapted = TransportAdapter::new(socket.boxed(), details.current_time.clone());
        adapted.set_timeout(details.timeout);
        if let Err(problem) = connection.complete_io(&mut adapted) {
            return Err(handshake_failed(problem));
        }
        let buffers = LazyBuffers::new(details.config.input_buffer_size(), details.config.output_buffer_size());
        Ok(Some(TlsTransport { buffers, stream: StreamOwned::new(connection, adapted) }))
    }
}

impl Transport for TlsTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    /// Send the first `amount` bytes the agent put in the output buffer.
    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let Some(output) = self.buffers.output().get(..amount) else {
            return Err(ureq::Error::Tls("Asked to send more bytes than were written."));
        };
        self.stream.write_all(output)?;
        Ok(())
    }

    /// Wait for bytes and add them to the input buffer. `false`: none came.
    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let input = self.buffers.input_append_buf();
        let amount = self.stream.read(input)?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        // (The TLS stream's socket, then that socket's own transport, which knows.)
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

// (ureq asks every connector and transport to be printable; these print
// their names only, never what passes through them.)
impl fmt::Debug for PinnedTls {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PinnedTls")
    }
}

impl fmt::Debug for TlsTransport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TlsTransport")
    }
}

/// The server's name for TLS, from the address asked for: an IP address,
/// or the host name typed. Our verifiers do not check it (see `pinned.rs`),
/// but TLS needs one.
fn server_name(details: &ConnectionDetails) -> Result<ServerName<'static>, ureq::Error> {
    let Some(authority) = details.uri.authority() else {
        return Err(ureq::Error::Tls("The address names no server."));
    };
    // An IPv6 address is written in brackets in a link; TLS wants it without.
    let host = authority.host().trim_start_matches('[').trim_end_matches(']').to_string();
    ServerName::try_from(host).map_err(|_| ureq::Error::Tls("The address is not a name TLS takes."))
}

/// A failed handshake as ureq's error. A key that is not the pinned one
/// gets its own sentence, so the person reads that, not a TLS code.
fn handshake_failed(problem: std::io::Error) -> ureq::Error {
    // (`get_ref` and `downcast_ref`: the TLS error rustls wrapped inside
    // the I/O error, when that is what it is. As Java's `getCause()` and
    // `instanceof`.)
    let inner = problem.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>());
    if let Some(rustls::Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)) = inner {
        return ureq::Error::Tls(KEY_DIFFERS);
    }
    ureq::Error::Io(problem)
}
