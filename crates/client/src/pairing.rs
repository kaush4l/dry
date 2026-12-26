//! Pairing: trading the code a server shows for a token, once, and
//! keeping what is needed to come back (`SavedPairing`).
//!
//! Two ways in:
//!
//! ```text
//!   with an invite link (it carries the pin):
//!     pair(invite, device) ──► connect pinned ──► POST /v1/pair ──► SavedPairing
//!
//!   with an address and a code typed by hand (no pin yet):
//!     look(address, port) ──► connect, learn the key ──► Looked { check: "K7Q2-M9XA-3HRT-WE6P" }
//!         the person compares the check words with what the server's screen shows
//!     seen.confirmed() ──► Confirmed         only when the person said they match
//!     pair_typed(confirmed, code, device) ──► connect pinned to what was seen ──► SavedPairing
//! ```
//!
//! The typed way is trust on first use, confirmed by eye: the client
//! cannot know the key beforehand, so the person checks that the words
//! match before the code is sent. `pair_typed` takes only a `Confirmed`,
//! which only `Looked::confirmed` makes, so the code cannot be sent without
//! that step being written.

use dry_core::remote::problem_in;
use crate::calls::{Reply, get, post};
use crate::connect::{learning_agent, pinned_agent};
use dry_core::remote::{Hello, Invite, PROTOCOL, PairAsk, Paired, Pin, address_checked, other_protocol};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt;

/// What a client keeps after pairing: the server's address and pin, and
/// this device's token, all it needs to reach that server again. Plain
/// data the app saves.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedPairing {
    /// The server's address: an IPv4 address or a host name.
    pub address: String,
    pub port: u16,
    /// The pin of the server's key, in its link form (43 characters).
    pub pin: String,
    /// The token this device sends from now on: 64 hex characters.
    pub token: String,
    /// The server's name, such as `Studio Mac`.
    pub name: String,
}

/// A server seen before pairing by typed address: who it says it is, and
/// the pin of the key it showed. Not yet trusted: the person compares its
/// `check` words with the server's screen, then `confirmed` makes it one.
/// Plain data the app saves while the person checks the words; the pin is
/// written in its link form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Looked {
    pub address: String,
    pub port: u16,
    // (`with`: written and read by the two functions in `pin_as_link`.)
    #[serde(with = "pin_as_link")]
    pub pin: Pin,
    /// The server's name.
    pub name: String,
}

impl SavedPairing {
    /// `address:port`, as the mirror and the sentences name the server.
    pub fn to(&self) -> String {
        format!("{}:{}", self.address, self.port)
    }
}

/// Printed without the token: a printed state must never hand it out.
impl fmt::Debug for SavedPairing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let SavedPairing { address, port, pin, name, .. } = self;
        write!(formatter, "SavedPairing {{ address: {address:?}, port: {port}, pin: {pin:?}, token: (not shown), name: {name:?} }}")
    }
}

/// A server seen by `look` whose check words the person said match the
/// server's screen: the only thing `pair_typed` takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirmed(Looked);

impl Looked {
    /// The words the person compares with the server's screen, such as `K7Q2-M9XA-3HRT-WE6P`.
    pub fn check(&self) -> String {
        self.pin.short()
    }

    /// The person said the check words match: this server may be sent the code.
    pub fn confirmed(self) -> Confirmed {
        Confirmed(self)
    }
}

/// A pin written as its link form, and read back from it.
mod pin_as_link {
    use dry_core::remote::Pin;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(pin: &Pin, writer: S) -> Result<S::Ok, S::Error> {
        writer.serialize_str(&pin.to_link())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(reader: D) -> Result<Pin, D::Error> {
        let text = String::deserialize(reader)?;
        Pin::from_link(&text).map_err(serde::de::Error::custom)
    }
}

/// Pair with the server an invite names. The connection is refused unless
/// the server holds the key the invite's pin is for.
pub fn pair(invite: &Invite, device_name: &str) -> Result<SavedPairing, String> {
    let to = format!("{}:{}", invite.address, invite.port);
    let agent = pinned_agent(invite.pin)?;
    let ask = PairAsk { code: invite.code.clone(), device: device_name.to_string() };
    let body = serde_json::to_value(&ask).map_err(|problem| format!("The pairing request could not be written: {problem}"))?;
    let reply = post(&agent, &to, "/v1/pair", None, &body)?;
    let paired: Paired = read(&reply)?;
    if paired.protocol != PROTOCOL {
        return Err(other_protocol(paired.protocol));
    }
    Ok(SavedPairing { address: invite.address.clone(), port: invite.port, pin: invite.pin.to_link(), token: paired.token, name: paired.name })
}

/// Look at the server at this address before pairing: learn its key's pin
/// and its name. Nothing secret is sent.
pub fn look(address: &str, port: u16) -> Result<Looked, String> {
    let address = address_checked(address.trim())?;
    let to = format!("{address}:{port}");
    let (agent, learn) = learning_agent()?;
    let reply = get(&agent, &to, "/v1/hello", None)?;
    let hello: Hello = read(&reply)?;
    if hello.protocol != PROTOCOL {
        return Err(other_protocol(hello.protocol));
    }
    let Some(pin) = learn.learned() else {
        return Err(format!("{to} answered without showing a key."));
    };
    Ok(Looked { address: address.to_string(), port, pin, name: hello.name })
}

/// Pair with a server looked at by `look`, once the person said the check
/// words match. From here on it is the same as pairing with an invite.
pub fn pair_typed(confirmed: &Confirmed, code: &str, device_name: &str) -> Result<SavedPairing, String> {
    let Confirmed(seen) = confirmed;
    let invite = Invite { address: seen.address.clone(), port: seen.port, code: code.to_string(), pin: seen.pin };
    pair(&invite, device_name)
}

/// The answer's body read as `T` when it was a 2xx; else the server's
/// refusal, as its own sentence.
// (`T: DeserializeOwned`: any message type that reads from JSON, as a Java
// generic method `<T> T read(Reply reply)`.)
fn read<T: DeserializeOwned>(reply: &Reply) -> Result<T, String> {
    if !(200..300).contains(&reply.status) {
        return Err(problem_in(reply).error);
    }
    serde_json::from_str(&reply.body).map_err(|problem| format!("The server's answer does not read: {problem}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> SavedPairing {
        SavedPairing { address: "192.168.1.20".into(), port: 8443, pin: "p".repeat(43), token: "secret".into(), name: "Studio Mac".into() }
    }

    #[test]
    fn kept_reads_back_from_json_unchanged() {
        let text = serde_json::to_string(&saved()).unwrap();
        assert_eq!(serde_json::from_str::<SavedPairing>(&text).unwrap(), saved());
    }

    #[test]
    fn the_token_is_never_printed() {
        let printed = format!("{:?}", saved());
        assert!(!printed.contains("secret"), "{printed}");
        assert!(printed.contains("token: (not shown)"), "{printed}");
    }

    #[test]
    fn kept_names_the_server_by_address_and_port() {
        assert_eq!(saved().to(), "192.168.1.20:8443");
    }

    #[test]
    fn a_refusal_reads_as_the_servers_own_sentence() {
        let refused = Reply { status: 410, body: r#"{"error":"No code is open.","code":"code_gone"}"#.into() };
        assert_eq!(read::<Paired>(&refused), Err("No code is open.".to_string()));
    }

    #[test]
    fn a_looked_server_gives_its_check_words() {
        let looked = Looked { address: "a".into(), port: 1, pin: Pin([0; 32]), name: "n".into() };
        assert_eq!(looked.check(), "AAAA-AAAA-AAAA-AAAA");
    }

    #[test]
    fn a_looked_server_reads_back_from_json_unchanged() {
        let looked = Looked { address: "a".into(), port: 1, pin: Pin([7; 32]), name: "n".into() };
        let text = serde_json::to_string(&looked).unwrap();
        assert!(text.contains(&Pin([7; 32]).to_link()), "{text}");
        assert_eq!(serde_json::from_str::<Looked>(&text).unwrap(), looked);
    }

    #[test]
    fn looking_at_an_address_with_odd_characters_is_refused_before_connecting() {
        let problem = look("mac@evil.example", 8443).unwrap_err();
        assert!(problem.contains("not an address"), "{problem}");
    }
}
