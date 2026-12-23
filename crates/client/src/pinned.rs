//! The check of who the server is: a client talks to a server only when it
//! holds the key the client was told to expect.
//!
//! **What a pin is.** When a server makes its identity, it makes a key
//! pair: a private half it never shows, and a public half it sends inside
//! its certificate at the start of every TLS connection. The pin is the
//! SHA-256 of that public half: 32 bytes, written in the invite link. A
//! client that holds the pin hashes the key the server sends and compares.
//!
//! ```text
//!   server ── certificate (holds the public key) ──► client
//!                                                      │ SHA-256 of the key
//!                                                      ▼
//!                                         equal to the pin?  no ──► refuse
//!                                                      │ yes
//!   server ── a signature made with the private key ─► client checks it with
//!                                                      the same public key
//! ```
//!
//! The second step matters as much as the first: anyone can copy a
//! certificate, but only the holder of the private half can sign the
//! handshake. So both steps are real checks here; neither is skipped.
//!
//! **Why the name in the certificate is not checked.** A browser trusts a
//! certificate because a well-known authority signed it for a name, such as
//! `example.com`, and so it checks the name. A home server has no such
//! signature: it signed its own certificate, and its address changes when
//! it joins another network. Its identity is its key, so the key is what
//! is checked, and the name and the address are not. (Java: as a custom
//! `X509TrustManager` that trusts one public key and nothing else.)
//!
//! | verifier | accepts                                              | for |
//! |----------|------------------------------------------------------|-----|
//! | `Pinned` | only the key whose pin it was given                  | every connection after pairing, and pairing by link |
//! | `Learn`  | the first key it sees, and from then on only that one | pairing by typed address: the person compares the check words by eye |
//!
//! (Java: both are classes implementing rustls's interface
//! `ServerCertVerifier`, which the TLS library calls during the handshake.)

use dry_core::remote::Pin;
use ring::digest::{SHA256, digest};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, Error, SignatureScheme};
use std::sync::{Arc, Mutex, MutexGuard};

/// Accepts a server only when the SHA-256 of its public key equals the pin.
#[derive(Debug)]
pub struct Pinned {
    pin: Pin,
    /// The crypto that checks the handshake's signatures.
    provider: Arc<CryptoProvider>,
}

/// Accepts the first server key it sees and records its pin; after that it
/// accepts only that key, as `Pinned` does.
#[derive(Debug)]
pub struct Learn {
    // (`Mutex`: the TLS library calls the verifier through `&self`, from
    // whichever thread connects, so the pin it learns is kept behind a lock.)
    learned: Mutex<Option<Pin>>,
    provider: Arc<CryptoProvider>,
}

impl Pinned {
    pub fn new(pin: Pin, provider: Arc<CryptoProvider>) -> Pinned {
        Pinned { pin, provider }
    }
}

impl Learn {
    pub fn new(provider: Arc<CryptoProvider>) -> Learn {
        Learn { learned: Mutex::new(None), provider }
    }

    /// The pin of the key seen, once a connection was made.
    pub fn learned(&self) -> Option<Pin> {
        *self.learned_lock()
    }

    /// The learned pin, through its lock.
    fn learned_lock(&self) -> MutexGuard<'_, Option<Pin>> {
        // (A lock is "poisoned" when a thread stopped while holding it. The
        // pin is set in one step, never half, so it is used as it is.)
        self.learned.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl ServerCertVerifier for Pinned {
    // (The parameters with `_` are what a browser-style check would use:
    // the chain of authorities, the name, a revocation answer, the time. A
    // pin needs none of them.)
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if pin_of(end_entity)? != self.pin {
            return Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure));
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, signed, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, signed, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

impl ServerCertVerifier for Learn {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let seen = pin_of(end_entity)?;
        let mut learned = self.learned_lock();
        match *learned {
            None => *learned = Some(seen),
            Some(known) if known == seen => {}
            // A second connection met another key: that is not the server
            // the person is comparing check words with.
            Some(_) => return Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)),
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, signed, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, signed, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// The pin of the public key inside a certificate: the same SHA-256 the
/// server works out for its invites.
pub fn pin_of(certificate: &CertificateDer<'_>) -> Result<Pin, Error> {
    let Ok(read) = webpki::EndEntityCert::try_from(certificate) else {
        return Err(Error::InvalidCertificate(CertificateError::BadEncoding));
    };
    let hashed = digest(&SHA256, read.subject_public_key_info().as_ref());
    // SHA-256 always gives 32 bytes. The server works its pin out the same
    // way (`Identity::pin` in its `identity.rs`); a test below checks that
    // the two agree.
    let mut bytes = [0u8; 32];
    bytes.copy_from_slice(hashed.as_ref());
    Ok(Pin(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::ring_provider;
    use dry_server::Identity;
    use rustls::crypto::CryptoProvider;
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    use rustls::server::{ClientHello, ResolvesServerCert};
    use rustls::sign::CertifiedKey;
    use rustls::{ClientConfig, ClientConnection, ServerConfig, ServerConnection};

    /// A server that shows `shown`'s certificate but signs with `signer`'s
    /// key. With one identity for both it is an honest server; with two it
    /// is someone who copied a certificate without its private key.
    #[derive(Debug)]
    struct Shows {
        key: Arc<CertifiedKey>,
    }

    impl ResolvesServerCert for Shows {
        fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
            Some(self.key.clone())
        }
    }

    fn server(shown: &Identity, signer: &Identity, provider: &Arc<CryptoProvider>) -> ServerConnection {
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(signer.key.clone()));
        let signing = provider.key_provider.load_private_key(key).unwrap();
        let certified = CertifiedKey::new(vec![CertificateDer::from(shown.certificate.clone())], signing);
        let config = ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(Shows { key: Arc::new(certified) }));
        ServerConnection::new(Arc::new(config)).unwrap()
    }

    fn client(verifier: Arc<dyn ServerCertVerifier>, provider: &Arc<CryptoProvider>) -> ClientConnection {
        let config = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        ClientConnection::new(Arc::new(config), ServerName::try_from("127.0.0.1").unwrap()).unwrap()
    }

    /// A whole TLS handshake in memory, the bytes handed between the two
    /// sides by hand. `Err` is the client's refusal.
    fn handshake(mut client: ClientConnection, mut server: ServerConnection) -> Result<(), Error> {
        while client.is_handshaking() || server.is_handshaking() {
            let mut bytes = Vec::new();
            while client.wants_write() {
                client.write_tls(&mut bytes).unwrap();
            }
            server.read_tls(&mut bytes.as_slice()).unwrap();
            // A server refusal shows up on the client's side next.
            let _ = server.process_new_packets();
            let mut back = Vec::new();
            while server.wants_write() {
                server.write_tls(&mut back).unwrap();
            }
            client.read_tls(&mut back.as_slice()).unwrap();
            client.process_new_packets()?;
            if bytes.is_empty() && back.is_empty() {
                break;
            }
        }
        Ok(())
    }

    #[test]
    fn pinned_accepts_the_key_it_was_given() {
        let provider = ring_provider();
        let identity = Identity::make(&[]).unwrap();
        let pinned = Arc::new(Pinned::new(identity.pin().unwrap(), provider.clone()));
        assert_eq!(handshake(client(pinned, &provider), server(&identity, &identity, &provider)), Ok(()));
    }

    #[test]
    fn pinned_refuses_another_key() {
        let provider = ring_provider();
        let expected = Identity::make(&[]).unwrap();
        let other = Identity::make(&[]).unwrap();
        let pinned = Arc::new(Pinned::new(expected.pin().unwrap(), provider.clone()));
        let refused = handshake(client(pinned, &provider), server(&other, &other, &provider));
        assert_eq!(refused, Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)));
    }

    #[test]
    fn pinned_refuses_a_copied_certificate_whose_key_the_server_does_not_hold() {
        let provider = ring_provider();
        let real = Identity::make(&[]).unwrap();
        let copier = Identity::make(&[]).unwrap();
        let pinned = Arc::new(Pinned::new(real.pin().unwrap(), provider.clone()));
        let refused = handshake(client(pinned, &provider), server(&real, &copier, &provider));
        assert_eq!(refused, Err(Error::InvalidCertificate(CertificateError::BadSignature)));
    }

    #[test]
    fn learn_records_the_first_key_and_then_refuses_another() {
        let provider = ring_provider();
        let first = Identity::make(&[]).unwrap();
        let second = Identity::make(&[]).unwrap();
        let learn = Arc::new(Learn::new(provider.clone()));
        assert_eq!(learn.learned(), None);
        assert_eq!(handshake(client(learn.clone(), &provider), server(&first, &first, &provider)), Ok(()));
        assert_eq!(learn.learned(), Some(first.pin().unwrap()));
        assert!(handshake(client(learn.clone(), &provider), server(&second, &second, &provider)).is_err());
        assert_eq!(learn.learned(), Some(first.pin().unwrap()));
    }

    #[test]
    fn the_pin_of_a_certificate_is_the_one_its_server_gives() {
        let identity = Identity::make(&[]).unwrap();
        assert_eq!(pin_of(&CertificateDer::from(identity.certificate.clone())), Ok(identity.pin().unwrap()));
        assert_eq!(pin_of(&CertificateDer::from(vec![1, 2, 3])), Err(Error::InvalidCertificate(CertificateError::BadEncoding)));
    }
}
