//! The server's identity: its certificate and private key, made once and
//! kept in the app's store, so every start shows devices the same key and
//! nobody has to pair again.
//!
//! ```text
//!   server/certificate.der   the certificate, public
//!   server/key.der           the private key (PKCS#8)
//! ```
//!
//! The key must stay private: whoever holds `key.der` can pretend to be this
//! server to every paired device. It lives under `state/`, which git
//! ignores; it is never shown, printed or sent (`Identity`'s own `Debug`
//! leaves it out). Keeping it in the system's keychain instead is later work.

use dry_server::{Identity, lan_address};
use std::net::IpAddr;

use crate::store::Store;

const CERTIFICATE: &str = "server/certificate.der";
const KEY: &str = "server/key.der";

/// The identity kept in `store`; made and kept first when there is none.
/// Its certificate names this machine's home-network address at the time
/// it is made; devices check the key's pin, not the names.
pub fn kept(store: &dyn Store) -> Result<Identity, String> {
    let certificate = store.read_bytes(CERTIFICATE)?;
    let key = store.read_bytes(KEY)?;
    if let (Some(certificate), Some(key)) = (certificate, key) {
        return Ok(Identity { certificate, key });
    }
    let addresses: Vec<IpAddr> = lan_address().map(IpAddr::V4).into_iter().collect();
    let made = Identity::make(&addresses)?;
    // The key first: a certificate is never kept without its key beside it.
    store.write_private(KEY, &made.key)?;
    store.write_bytes(CERTIFICATE, &made.certificate)?;
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Database;

    #[test]
    fn the_identity_is_made_once_and_read_back_the_same() {
        let store = Database::in_memory();
        let first = kept(&store).unwrap();
        let again = kept(&store).unwrap();
        assert_eq!(first, again);
        assert_eq!(first.pin(), again.pin());
        assert_eq!(store.read_bytes(KEY), Ok(Some(first.key.clone())));
    }
}
