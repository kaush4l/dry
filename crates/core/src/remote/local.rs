//! What only a program on the server's own machine is told, beside what it
//! may ask (`CallAsk` and `WaitAsk`, in `sessions.rs`): the pairing code
//! that is open, and the devices that are paired. The command line reads
//! both (`dry pair`, `dry devices`); no device and no page ever does.
//!
//! ```text
//!   GET /v1/pairing ──► OpenPairing    the code open now, as the server's own page shows it
//!   GET /v1/devices ──► ListedDevices  every paired device: its id, its name, two times
//! ```
//!
//! A pairing code lets a device in, so it is shown only at the machine
//! that made it: on the server's page, and to a program that holds the
//! host's own token. Of a device, what is told is what the server's page
//! lists. The hash of its token stays in the server.

use super::{Grant, Invite};
use serde::{Deserialize, Serialize};
use std::ops::Not;

/// `GET /v1/pairing`: the pairing code open now, as a person reads it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenPairing {
    /// The code as it is read out: `ABC-234`.
    pub code: String,
    /// Where the other device reaches the server: `192.168.1.20:8443`.
    pub address: String,
    /// The words the other device shows, to compare: `K7Q2-M9XA-3HRT-WE6P`.
    pub check: String,
    /// The link that carries all of it, which the QR picture holds.
    pub link: String,
    /// What the device that trades this code is let in as: the server's
    /// remote control, with this grant. Left out for an ordinary pairing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<Grant>,
    /// When the code runs out, in seconds since 1970; 0 when not told (an
    /// older host).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub until: u64,
}

/// Whether a time was not given: it is then left out.
fn is_zero(seconds: &u64) -> bool {
    *seconds == 0
}

impl OpenPairing {
    /// What a person is shown of an invite.
    pub fn of(invite: &Invite) -> OpenPairing {
        OpenPairing { code: read_out(&invite.code), address: format!("{}:{}", invite.address, invite.port), check: invite.pin.short(), link: invite.link(), grant: None, until: 0 }
    }

    /// The same, saying what the code carries and when it runs out.
    pub fn carrying(self, grant: Option<Grant>, until: u64) -> OpenPairing {
        OpenPairing { grant, until, ..self }
    }
}

/// A code as it is read out, in two halves: `ABC-234`. A code of another
/// length is left as it is.
pub fn read_out(code: &str) -> String {
    if code.len() != 6 || !code.is_ascii() {
        return code.to_string();
    }
    format!("{}-{}", &code[..3], &code[3..])
}

/// One paired device, as the server's page lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PairedDevice {
    /// `d3`: what `forget_device` names it by.
    pub id: String,
    /// What the device called itself.
    pub name: String,
    /// When it paired, in seconds since 1970.
    pub paired: u64,
    /// When it last opened the stream of changes, in seconds since 1970.
    pub seen: u64,
    /// It is the server's one remote control. Left out when it is not.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub remote: bool,
    /// What it may do, when it has a grant; one without is asked of the
    /// person's switches. Left out when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<Grant>,
}

/// `GET /v1/devices`: every paired device, in the order they paired.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListedDevices {
    pub devices: Vec<PairedDevice>,
}

#[cfg(test)]
mod tests {
    use super::super::Pin;
    use super::*;

    #[test]
    fn a_code_is_read_out_in_two_halves() {
        assert_eq!(read_out("ABC234"), "ABC-234");
        assert_eq!(read_out("AB"), "AB");
    }

    #[test]
    fn an_open_pairing_is_the_invite_as_a_person_reads_it_and_its_link_reads_back() {
        let invite = Invite { address: "192.168.1.20".into(), port: 8443, code: "ABC234".into(), pin: Pin([7; 32]) };
        let open = OpenPairing::of(&invite);
        assert_eq!((open.code.as_str(), open.address.as_str()), ("ABC-234", "192.168.1.20:8443"));
        assert_eq!(open.check, invite.pin.short());
        assert_eq!(Invite::read(&open.link), Ok(invite));
        let written = serde_json::to_value(&open).unwrap();
        let fields: Vec<&String> = written.as_object().unwrap().keys().collect();
        assert_eq!(fields, ["code", "address", "check", "link"]);
    }

    #[test]
    fn a_listed_device_is_written_with_its_four_fields_and_nothing_of_its_token() {
        let listed = ListedDevices { devices: vec![PairedDevice { id: "d1".into(), name: "phone".into(), paired: 10, seen: 20, remote: false, grant: None }] };
        assert_eq!(serde_json::to_string(&listed).unwrap(), r#"{"devices":[{"id":"d1","name":"phone","paired":10,"seen":20}]}"#);
    }

    #[test]
    fn the_remote_device_is_listed_with_its_grant_and_a_list_from_an_older_host_reads_as_no_grant() {
        let remote = PairedDevice { id: "d2".into(), name: "phone".into(), paired: 10, seen: 20, remote: true, grant: Some(Grant::Watch) };
        let written = serde_json::to_string(&remote).unwrap();
        assert_eq!(written, r#"{"id":"d2","name":"phone","paired":10,"seen":20,"remote":true,"grant":"watch"}"#);
        assert_eq!(serde_json::from_str::<PairedDevice>(&written).unwrap(), remote);
        let older: PairedDevice = serde_json::from_str(r#"{"id":"d1","name":"phone","paired":10,"seen":20}"#).unwrap();
        assert_eq!((older.remote, older.grant), (false, None));
    }

    #[test]
    fn an_open_pairing_says_what_its_code_carries_only_when_it_carries_a_grant() {
        let invite = Invite { address: "studio.local".into(), port: 8443, code: "ABC234".into(), pin: Pin([7; 32]) };
        let open = OpenPairing::of(&invite).carrying(Some(Grant::Control), 1_765_800_300);
        let written = serde_json::to_value(&open).unwrap();
        assert_eq!((written["grant"].as_str(), written["until"].as_u64(), written["address"].as_str()), (Some("control"), Some(1_765_800_300), Some("studio.local:8443")));
        assert_eq!(serde_json::from_value::<OpenPairing>(written).unwrap(), open);
        let older: OpenPairing = serde_json::from_str(r#"{"code":"ABC-234","address":"192.168.1.20:8443","check":"K7Q2","link":"x"}"#).unwrap();
        assert_eq!((older.grant, older.until), (None, 0));
    }
}
