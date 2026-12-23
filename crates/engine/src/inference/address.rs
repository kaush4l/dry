//! inference/address.rs: what an address says about where a request goes: to this computer or over a
//! network, and so whether a key may go with it.
//!
//! The one rule for both hosts: `crates/agent/src/transport.rs` compiles this same file in
//! (`#[path]`), so a key is held back by one text, not by two that can drift apart.

/// The names this computer has for itself.
const HERE: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// Whether an address may be sent a key: over https, or plain http to this computer (where nothing
/// travels on a network).
pub fn may_carry_a_key(address: &str) -> bool {
    address.starts_with("https://") || is_here(address)
}

/// Whether an address is this computer. The host is compared whole: neither
/// `http://127.0.0.1.example/` nor `http://127.0.0.1:1@example/`, whose host is `example`, is here.
pub fn is_here(address: &str) -> bool {
    let Some(rest) = address.strip_prefix("http://").or_else(|| address.strip_prefix("https://")) else {
        return false;
    };
    // (A browser reads `\` as `/`.)
    let host_and_port = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    for here in HERE {
        let Some(port) = host_and_port.strip_prefix(here) else { continue };
        let digits = port.strip_prefix(':').unwrap_or(port);
        let has_colon = digits.len() < port.len();
        if port.is_empty() || (has_colon && digits.chars().all(|letter| letter.is_ascii_digit())) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod address_tests {
    use super::*;

    #[test]
    fn a_key_goes_over_https_or_to_this_computer_and_nowhere_else() {
        for fine in ["https://models.example/v1", "http://127.0.0.1:1234/v1", "http://localhost/v1", "http://[::1]:80", "http://localhost"] {
            assert!(may_carry_a_key(fine), "{fine}");
        }
        for refused in ["http://models.example/v1", "http://192.168.1.4:1234/v1", "http://127.0.0.1.example/v1", "http://localhost.example", "ftp://localhost", "localhost:1234", ""] {
            assert!(!may_carry_a_key(refused), "{refused}");
        }
    }

    #[test]
    fn an_address_that_only_begins_like_this_computer_is_not_this_computer() {
        for elsewhere in ["http://127.0.0.1:1@models.example/v1", "http://localhost:@models.example", "http://127.0.0.1\t.example/", "http://[::1].example/"] {
            assert!(!is_here(elsewhere), "{elsewhere}");
        }
        assert!(is_here("https://localhost:8443/v1"));
    }
}
