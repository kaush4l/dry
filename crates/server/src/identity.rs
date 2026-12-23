//! The Mac's identity: a certificate and a key it makes for itself, once,
//! so every connection is TLS, and the pin a device checks to know it
//! reached this Mac and no other.
//!
//! ```text
//!   make ──► Identity { certificate, key }   kept as bytes in the app's store
//!               │
//!               ├── pin()  SHA-256 of the public key: what the invite and a paired device carry
//!               └── tls()  the TLS settings the server listens with
//! ```
//!
//! The pin is the hash of the public key, not of the certificate: the
//! certificate can be made again with new addresses (the Mac moved to
//! another network) and the pin stays, so nobody has to pair again. It is
//! exactly what `curl --pinnedpubkey sha256//…` checks.
//!
//! Also here: `lan_address`, the Mac's address on the home network, which
//! the invite names.

use dry_core::remote::Pin;
use rcgen::{CertificateParams, KeyPair};
use ring::digest::{SHA256, digest};
use rustls::ServerConfig;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::Arc;

/// The Mac's certificate and its private key, each as DER bytes (the key
/// in PKCS#8 form).
#[derive(Clone, PartialEq)]
pub struct Identity {
    pub certificate: Vec<u8>,
    pub key: Vec<u8>,
}

/// Printed without the key: a printed state must never hand it out.
impl fmt::Debug for Identity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Identity {{ certificate: {} bytes, key: (not shown) }}", self.certificate.len())
    }
}

impl Identity {
    /// A new key and a certificate for it, valid for `localhost`,
    /// `127.0.0.1` and these addresses. Names only matter to browsers;
    /// a native device checks the pin.
    pub fn make(addresses: &[IpAddr]) -> Result<Identity, String> {
        let mut names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
        for address in addresses {
            let name = address.to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let failed = |problem: rcgen::Error| format!("The server could not make its certificate: {problem}");
        let key = KeyPair::generate().map_err(failed)?;
        let params = CertificateParams::new(names).map_err(failed)?;
        let certificate = params.self_signed(&key).map_err(failed)?;
        Ok(Identity { certificate: certificate.der().to_vec(), key: key.serialize_der() })
    }

    /// The pin: the SHA-256 of the public key inside the certificate.
    pub fn pin(&self) -> Result<Pin, String> {
        let der = CertificateDer::from(self.certificate.as_slice());
        let certificate = webpki::EndEntityCert::try_from(&der)
            .map_err(|problem| format!("The server's certificate does not read: {problem}. Make a new one."))?;
        let public_key = certificate.subject_public_key_info();
        let hashed = digest(&SHA256, public_key.as_ref());
        // SHA-256 always gives 32 bytes. The client works the pin out the
        // same way (`pin_of` in the client's `pinned.rs`); a client test
        // checks that the two agree.
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(hashed.as_ref());
        Ok(Pin(bytes))
    }

    /// The TLS settings the server listens with: this certificate and key,
    /// no client certificates (a device proves itself with its token).
    pub fn tls(&self) -> Result<ServerConfig, String> {
        let provider = ring_provider();
        let certificate = CertificateDer::from(self.certificate.clone());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone()));
        let failed = |problem: rustls::Error| format!("The server's certificate and key do not make TLS settings: {problem}. Make a new identity.");
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(failed)?
            .with_no_client_auth()
            .with_single_cert(vec![certificate], key)
            .map_err(failed)?;
        Ok(config)
    }
}

/// The crypto rustls uses here: ring's, the only crypto backend in this
/// build. It is named, not left to rustls to find, so that a second one
/// arriving with some later dependency cannot change what is used.
// (`allow(deprecated)`: rustls 0.23.48 marks ring's set as old because it
// lacks the post-quantum key exchange. ring is the backend this project
// chose; the warning is noted here once instead of on every build.)
#[allow(deprecated)]
fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// The Mac's IPv4 address on the home network, or `None` when it has none.
/// Found by asking the system which address it would send from to a
/// far address; a UDP "connect" sends no packet.
pub fn lan_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // 192.0.2.1 is an address kept for documentation: nothing answers it,
    // and nothing is sent to it.
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if !address.is_unspecified() && !address.is_loopback() => Some(address),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::PublicKeyData;

    #[test]
    fn the_pin_matches_the_key() {
        let identity = Identity::make(&[IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20))]).unwrap();
        let key = KeyPair::try_from(identity.key.as_slice()).unwrap();
        let from_key = digest(&SHA256, &key.subject_public_key_info());
        assert_eq!(identity.pin().unwrap().0.as_slice(), from_key.as_ref());
    }

    #[test]
    fn two_identities_have_two_pins() {
        let first = Identity::make(&[]).unwrap();
        let second = Identity::make(&[]).unwrap();
        assert_ne!(first.pin().unwrap(), second.pin().unwrap());
    }

    #[test]
    fn an_identity_makes_tls_settings() {
        let identity = Identity::make(&[]).unwrap();
        assert!(identity.tls().is_ok());
    }

    #[test]
    fn bad_bytes_are_a_sentence() {
        let broken = Identity { certificate: vec![1, 2, 3], key: vec![4, 5, 6] };
        assert!(broken.pin().unwrap_err().contains("does not read"));
        assert!(broken.tls().unwrap_err().contains("Make a new identity"));
    }

    #[test]
    fn the_key_is_never_printed() {
        let identity = Identity::make(&[]).unwrap();
        assert!(format!("{identity:?}").contains("key: (not shown)"));
    }
}
