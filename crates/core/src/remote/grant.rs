//! A grant: what one device may do, said once on the server's own machine
//! when the device is let in, and kept with the device. It is how a phone
//! becomes the Mac's remote control: the person picks one of two on the
//! Mac, shows the phone a QR picture, and the phone that scans it gets
//! exactly that.
//!
//! ```text
//!   on the Mac: "Watch only" or "Remote control" ──► a pairing code that carries the grant
//!   the phone trades the code (POST /v1/pair)    ──► PairedAs { token, …, "remote": true, "grant": "watch" }
//!   every request of that phone, from then on    ──► asked of its grant alone, never of the switches
//! ```
//!
//! | grant     | sees instances and sessions | types, sizes, stops, removes, opens, starts, says, answers |
//! |-----------|-----------------------------|-------------------------------------------------------------|
//! | `watch`   | yes                         | no: it changes nothing                                      |
//! | `control` | yes                         | yes: it types as the person                                 |
//!
//! A device paired the ordinary way has no grant, and is asked of the
//! person's switches, as it always was. A grant is never something a
//! device asks for: no message a device sends carries one. This file only
//! names the two and the answer that tells a device which it got; the
//! server's `grants.rs` is the one place that decides by them.

use super::Paired;
use serde::{Deserialize, Serialize};
use std::ops::Not;

/// What a device was let in to do. In JSON: `"watch"`, `"control"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grant {
    /// It sees, and changes nothing.
    Watch,
    /// It sees and does everything a device can: it types as the person.
    Control,
}

impl Grant {
    /// The grant a word names, as a tool or a flag is given it.
    pub fn named(word: &str) -> Result<Grant, String> {
        match word {
            "watch" => Ok(Grant::Watch),
            "control" => Ok(Grant::Control),
            other => Err(format!("{other:?}: a grant is watch or control")),
        }
    }

    /// Its word, as `named` reads it and JSON writes it.
    pub fn word(self) -> &'static str {
        match self {
            Grant::Watch => "watch",
            Grant::Control => "control",
        }
    }

    /// What it lets a device do, as the person reads it.
    pub fn says(self) -> &'static str {
        match self {
            Grant::Watch => "it may watch, and changes nothing",
            Grant::Control => "it may see and type, as you",
        }
    }
}

/// The answer to a pairing, with what the device was let in as. For an
/// ordinary pairing it is written exactly as `Paired` is, so a client built
/// before there were grants reads what it always read; a device paired as
/// the remote control is told so, and with which grant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PairedAs {
    // (`flatten`: the fields of `Paired` are written as this answer's own.)
    #[serde(flatten)]
    pub paired: Paired,
    /// This device is the server's one remote control: the next device
    /// paired as one takes its place.
    // (`skip_serializing_if`: left out when false, and read as false when
    // left out.)
    #[serde(default, skip_serializing_if = "Not::not")]
    pub remote: bool,
    /// What this device may do, when it was given a grant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<Grant>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::PROTOCOL;

    fn paired() -> Paired {
        Paired { token: "ab".repeat(32), device: "d3".into(), name: "Studio Mac".into(), protocol: PROTOCOL }
    }

    #[test]
    fn a_grant_is_one_of_two_words_and_any_other_word_is_refused() {
        assert_eq!((Grant::named("watch"), Grant::named("control")), (Ok(Grant::Watch), Ok(Grant::Control)));
        for grant in [Grant::Watch, Grant::Control] {
            assert_eq!(Grant::named(grant.word()), Ok(grant));
            assert_eq!(serde_json::to_string(&grant).unwrap(), format!("\"{}\"", grant.word()));
        }
        for no_grant in ["", "Control", "admin", "all", "watch,control"] {
            assert_eq!(Grant::named(no_grant), Err(format!("{no_grant:?}: a grant is watch or control")));
            assert!(serde_json::from_str::<Grant>(&format!("\"{no_grant}\"")).is_err(), "{no_grant}");
        }
    }

    #[test]
    fn an_ordinary_pairing_answers_exactly_as_it_did_before_there_were_grants() {
        let ordinary = PairedAs { paired: paired(), remote: false, grant: None };
        assert_eq!(serde_json::to_string(&ordinary).unwrap(), serde_json::to_string(&paired()).unwrap());
        // And an answer from a server built before grants reads as no grant.
        let older: PairedAs = serde_json::from_str(&serde_json::to_string(&paired()).unwrap()).unwrap();
        assert_eq!(older, ordinary);
    }

    #[test]
    fn a_remote_pairing_says_so_and_an_older_client_still_reads_its_token() {
        let remote = PairedAs { paired: paired(), remote: true, grant: Some(Grant::Watch) };
        let sent = serde_json::to_string(&remote).unwrap();
        assert!(sent.ends_with(r#""name":"Studio Mac","protocol":1,"remote":true,"grant":"watch"}"#), "{sent}");
        // The native client reads a `Paired`, and passes over what it does not know.
        let as_it_was: Paired = serde_json::from_str(&sent).unwrap();
        assert_eq!(as_it_was, paired());
        assert_eq!(serde_json::from_str::<PairedAs>(&sent).unwrap(), remote);
    }

    #[test]
    fn the_token_is_not_printed_with_the_answer() {
        let printed = format!("{:?}", PairedAs { paired: paired(), remote: true, grant: Some(Grant::Control) });
        assert!(!printed.contains(&"ab".repeat(32)) && printed.contains("token: (not shown)"), "{printed}");
    }
}
