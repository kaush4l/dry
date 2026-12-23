//! An invite: what the Mac shows (as a link and a QR picture) so a phone
//! can pair with it, and the pin that proves the phone reached the right Mac.
//!
//! ```text
//! https://192.168.1.20:8443/#pair=ABC234&pin=q3Jt…(43 characters)
//!         └── address ──┘ └port┘    └code┘     └── the Mac's key, hashed ──┘
//! ```
//!
//! The part after `#` never reaches a server or its logs. The pin is the
//! SHA-256 of the Mac's public key, worked out by the server; this file
//! only carries its 32 bytes and writes them three ways:
//!
//! | form        | for                         | example                    |
//! |-------------|-----------------------------|----------------------------|
//! | `to_link`   | the invite link (base64url) | `q3Jt…` (43 characters)    |
//! | `to_curl`   | `curl --pinnedpubkey`       | `sha256//q3Jt…=` (base64)  |
//! | `short`     | the person checking by eye  | `K7Q2-M9XA-3HRT-WE6P`      |
//!
//! Base64 is written here by hand (about 40 lines below) so the core needs
//! no other crate for it. The check words use the pairing code's own 32
//! letters instead, which are never read wrong (no `I`, `O`, `0` or `1`):
//! 16 letters of 5 bits each are the first 80 bits of the pin, far too many
//! for anyone to make a key whose pin starts the same.

/// The SHA-256 of a server's public key: its identity, which stays the same
/// when its certificate is made again with new addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin(pub [u8; 32]);

/// What a phone needs to pair: where the Mac is, the code it shows, and its pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invite {
    /// An IPv4 address or a host name: only `a-z`, `A-Z`, `0-9`, `.` and
    /// `-` (not an IPv6 address: its `:` would read as the port's).
    pub address: String,
    pub port: u16,
    /// The pairing code, such as `ABC234`.
    pub code: String,
    pub pin: Pin,
}

impl Pin {
    /// A pin from its link form: 43 base64url characters, no padding.
    pub fn from_link(text: &str) -> Result<Pin, String> {
        let refused = || format!("{text}: not a pin. A pin is 43 characters of A-Z, a-z, 0-9, - and _.");
        let bytes = decode(text, URL).ok_or_else(refused)?;
        // (`try_into`: a list of bytes into a fixed array of 32, refused for any other length.)
        let pin = Pin(bytes.try_into().map_err(|_| refused())?);
        // The last character carries two spare bits; only the one way of
        // writing a pin is taken, so a pin always reads back as it was written.
        if pin.to_link() != text {
            return Err(refused());
        }
        Ok(pin)
    }

    /// The pin as the invite link writes it: base64url, no padding, 43 characters.
    pub fn to_link(&self) -> String {
        encode(&self.0, URL, false)
    }

    /// The pin as curl's `--pinnedpubkey` takes it: `sha256//` and standard base64.
    pub fn to_curl(&self) -> String {
        format!("sha256//{}", encode(&self.0, STANDARD, true))
    }

    /// The check words: the first 80 bits of the pin as 16 of the code's
    /// letters, in four groups, as `K7Q2-M9XA-3HRT-WE6P`, for the person to
    /// compare with what the server shows.
    pub fn short(&self) -> String {
        let mut letters = String::new();
        // The first 10 bytes are 80 bits, read 5 at a time: 16 letters.
        // Bits read but not yet a letter, and how many there are.
        let mut bits: u32 = 0;
        let mut count = 0;
        for &byte in &self.0[..10] {
            bits = (bits << 8) | u32::from(byte);
            count += 8;
            while count >= 5 {
                count -= 5;
                let index = (bits >> count) & 0b1_1111;
                letters.push(char::from(CHECK_LETTERS[index as usize]));
            }
            // Keep only the bits not yet used.
            bits &= (1 << count) - 1;
        }
        // Always 16 letters, so the four groups are always there.
        format!("{}-{}-{}-{}", &letters[0..4], &letters[4..8], &letters[8..12], &letters[12..16])
    }
}

impl Invite {
    /// The link the Mac shows and the QR picture holds.
    pub fn link(&self) -> String {
        format!("https://{}:{}/#pair={}&pin={}", self.address, self.port, self.code, self.pin.to_link())
    }

    /// An invite from its link, or why the link is not one.
    pub fn read(link: &str) -> Result<Invite, String> {
        let link = link.trim();
        let Some(rest) = link.strip_prefix("https://") else {
            return Err(format!("{link}: an invite starts with https://"));
        };
        let Some((place, after)) = rest.split_once('#') else {
            return Err(format!("{link}: an invite has #pair=…&pin=… at its end."));
        };
        let place = place.trim_end_matches('/');
        if place.starts_with('[') {
            return Err(format!("{link}: an invite names an IPv4 address or a name, not an IPv6 address."));
        }
        let Some((address, port)) = place.rsplit_once(':') else {
            return Err(format!("{link}: an invite names a port, as in 192.168.1.20:8443."));
        };
        address_checked(address)?;
        let Ok(port) = port.parse::<u16>() else {
            return Err(format!("{link}: {port} is not a port."));
        };
        let mut code = None;
        let mut pin = None;
        for pair in after.split('&') {
            match pair.split_once('=') {
                Some(("pair", value)) => code = Some(value.to_string()),
                Some(("pin", value)) => pin = Some(Pin::from_link(value)?),
                // A later version may add more; they are skipped.
                _ => {}
            }
        }
        let Some(code) = code.filter(|code| !code.is_empty()) else {
            return Err(format!("{link}: the invite has no pairing code (pair=…)."));
        };
        let Some(pin) = pin else {
            return Err(format!("{link}: the invite has no pin (pin=…)."));
        };
        Ok(Invite { address: address.to_string(), port, code, pin })
    }
}

/// The address when it is one an invite may name: an IPv4 address or a
/// host name, only `a-z`, `A-Z`, `0-9`, `.` and `-`. Anything else, such as
/// `@`, `/` or a space, would change where a request really goes.
pub fn address_checked(address: &str) -> Result<&str, String> {
    let fits = |letter: char| letter.is_ascii_alphanumeric() || letter == '.' || letter == '-';
    if address.is_empty() || !address.chars().all(fits) {
        return Err(format!("{address}: not an address. An address is like 192.168.1.20 or studio.local."));
    }
    Ok(address)
}

/// The letters of the check words: the pairing code's own 32, which are
/// never read wrong.
const CHECK_LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

// Base64 writes every 3 bytes (24 bits) as 4 characters of 6 bits each,
// picked from a 64-letter alphabet. The two alphabets differ only in their
// last two letters: `+/` in standard base64, `-_` in the URL-safe one, whose
// letters need no escaping in a link. Standard base64 pads the end with `=`
// to a multiple of 4 characters; the link form leaves the padding off.

const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Bytes as base64 in this alphabet, padded with `=` when asked.
fn encode(bytes: &[u8], alphabet: &[u8; 64], padded: bool) -> String {
    let mut text = String::new();
    // (`chunks(3)`: the bytes three at a time; the last group may be shorter.)
    for group in bytes.chunks(3) {
        // The group's bytes side by side in one 24-bit number, missing ones as 0.
        let mut bits: u32 = 0;
        for place in 0..3 {
            bits = (bits << 8) | u32::from(group.get(place).copied().unwrap_or(0));
        }
        // 1 byte fills 2 characters, 2 bytes fill 3, 3 bytes fill 4.
        let characters = group.len() + 1;
        for place in 0..4 {
            if place < characters {
                let index = (bits >> (18 - 6 * place)) & 0b11_1111;
                text.push(char::from(alphabet[index as usize]));
            } else if padded {
                text.push('=');
            }
        }
    }
    text
}

/// Base64 in this alphabet (no padding) as bytes, or `None` when a
/// character is not in it.
fn decode(text: &str, alphabet: &[u8; 64]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    // Bits read but not yet a whole byte, and how many there are.
    let mut bits: u32 = 0;
    let mut count = 0;
    for letter in text.bytes() {
        let value = alphabet.iter().position(|&known| known == letter)?;
        bits = (bits << 6) | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            // Keep only the bits not yet used.
            bits &= (1 << count) - 1;
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_words_are_sixteen_of_the_code_letters_in_four_groups() {
        let words = Pin([0xff; 32]).short();
        assert_eq!(words, "9999-9999-9999-9999");
        let letters: String = Pin([0x5a; 32]).short().replace('-', "");
        assert_eq!(letters.len(), 16);
        assert!(letters.bytes().all(|letter| CHECK_LETTERS.contains(&letter)), "{letters}");
    }

    #[test]
    fn an_address_with_at_slash_or_space_is_refused() {
        let pin = Pin([0; 32]).to_link();
        for address in ["192.168.1.20:8443@evil.example", "a/b", "a b", "a?b"] {
            let link = format!("https://{address}:8443/#pair=ABC234&pin={pin}");
            let problem = Invite::read(&link).unwrap_err();
            assert!(problem.contains("not an address"), "{link}: {problem}");
        }
        assert_eq!(address_checked("studio.local"), Ok("studio.local"));
    }

    /// A pin whose bytes count up: 0, 1, 2, … 31.
    fn counting() -> Pin {
        let mut bytes = [0u8; 32];
        for (place, byte) in bytes.iter_mut().enumerate() {
            *byte = place as u8;
        }
        Pin(bytes)
    }

    #[test]
    fn base64_matches_the_standards_own_examples() {
        // RFC 4648, section 10.
        let examples = [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")];
        for (plain, written) in examples {
            assert_eq!(encode(plain.as_bytes(), STANDARD, true), written);
            assert_eq!(decode(written.trim_end_matches('='), STANDARD), Some(plain.as_bytes().to_vec()));
        }
    }

    #[test]
    fn the_url_alphabet_differs_only_in_its_last_two_letters() {
        assert_eq!(encode(&[0xfb, 0xff], STANDARD, true), "+/8=");
        assert_eq!(encode(&[0xfb, 0xff], URL, false), "-_8");
        assert_eq!(decode("-_8", URL), Some(vec![0xfb, 0xff]));
        assert_eq!(decode("+/8", URL), None);
    }

    #[test]
    fn a_pin_is_written_three_ways() {
        let pin = counting();
        assert_eq!(pin.to_link(), "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8");
        assert_eq!(pin.to_curl(), "sha256//AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=");
        assert_eq!(pin.short(), "AAAS-EA2E-AWDA-QCAK");
        assert_eq!(Pin::from_link(&pin.to_link()), Ok(pin));
    }

    #[test]
    fn a_bad_pin_is_refused() {
        let good = counting().to_link();
        for bad in ["", "short", &good[..42], &format!("{good}A"), &good.replace('A', "*"), "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh9"] {
            let problem = Pin::from_link(bad).unwrap_err();
            assert!(problem.contains("not a pin"), "{bad}: {problem}");
        }
    }

    #[test]
    fn an_invite_link_reads_back_as_the_same_invite() {
        let invite = Invite { address: "192.168.1.20".into(), port: 8443, code: "ABC234".into(), pin: counting() };
        let link = invite.link();
        assert_eq!(link, "https://192.168.1.20:8443/#pair=ABC234&pin=AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8");
        assert_eq!(Invite::read(&link), Ok(invite));
    }

    #[test]
    fn a_link_that_is_not_an_invite_says_what_is_missing() {
        let pin = counting().to_link();
        let cases = [
            ("http://mac:8443/#pair=A&pin=x", "starts with https://"),
            ("https://mac:8443/", "#pair=…&pin=…"),
            ("https://mac/#pair=A", "names a port"),
            ("https://mac:port/#pair=A", "port is not a port"),
            (&format!("https://mac:8443/#pin={pin}"), "no pairing code"),
            ("https://mac:8443/#pair=ABC234", "no pin"),
            ("https://mac:8443/#pair=ABC234&pin=nope", "not a pin"),
            (&format!("https://[::1]:8443/#pair=A&pin={pin}"), "not an IPv6 address"),
        ];
        for (link, said) in cases {
            let problem = Invite::read(link).unwrap_err();
            assert!(problem.contains(said), "{link}: {problem}");
        }
    }
}
