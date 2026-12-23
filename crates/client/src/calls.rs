//! One call to the server: send a request, get back its status and its
//! body as text. What the answer means is decided elsewhere
//! (`actions.rs`); a call only says, in a sentence, why it could not be
//! made at all.
//!
//! | function | sends                                   |
//! |----------|-----------------------------------------|
//! | `get`    | `GET` with the token, when there is one |
//! | `post`   | `POST` of a JSON body, with the token, when there is one |
//!
//! The token goes only in the `authorization` header, never in the address.

use serde_json::Value;
use ureq::Agent;

/// A server's answer: its HTTP status and its body as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

/// `GET` an address, with the token when given.
pub fn get(agent: &Agent, to: &str, path: &str, token: Option<&str>) -> Result<Reply, String> {
    let mut request = agent.get(format!("https://{to}{path}"));
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let answer = request.call().map_err(|problem| sentence_for(to, &problem))?;
    reply(to, answer)
}

/// `POST` a JSON body to an address, with the token when given.
pub fn post(agent: &Agent, to: &str, path: &str, token: Option<&str>, body: &Value) -> Result<Reply, String> {
    let mut request = agent.post(format!("https://{to}{path}")).header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let answer = request.send(body.to_string()).map_err(|problem| sentence_for(to, &problem))?;
    reply(to, answer)
}

/// The status and the whole body of an answer.
fn reply(to: &str, mut answer: ureq::http::Response<ureq::Body>) -> Result<Reply, String> {
    let status = answer.status().as_u16();
    let body = answer.body_mut().read_to_string().map_err(|problem| sentence_for(to, &problem))?;
    Ok(Reply { status, body })
}

/// Why a server at `to` (`address:port`) could not be reached or read, in
/// a sentence for the person.
pub fn sentence_for(to: &str, problem: &ureq::Error) -> String {
    match problem {
        // Our own sentences, such as "This is not the machine you paired with…".
        ureq::Error::Tls(words) => words.to_string(),
        ureq::Error::Timeout(_) => format!("{to} did not answer in time."),
        ureq::Error::HostNotFound => format!("{to}: no machine has that name on this network."),
        ureq::Error::ConnectionFailed => format!("Nothing answers at {to}. Is the server switched on there?"),
        ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::ConnectionRefused => {
            format!("Nothing answers at {to}. Is the server switched on there?")
        }
        other => format!("{to} could not be reached: {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::KEY_DIFFERS;
    use std::io;

    const TO: &str = "192.168.1.20:8443";

    #[test]
    fn a_wrong_key_reads_as_its_own_sentence() {
        assert_eq!(sentence_for(TO, &ureq::Error::Tls(KEY_DIFFERS)), KEY_DIFFERS);
    }

    #[test]
    fn a_refused_connection_asks_whether_the_server_is_on() {
        let refused = ureq::Error::Io(io::Error::from(io::ErrorKind::ConnectionRefused));
        assert_eq!(sentence_for(TO, &refused), "Nothing answers at 192.168.1.20:8443. Is the server switched on there?");
    }

    #[test]
    fn any_other_problem_names_the_address() {
        let reset = ureq::Error::Io(io::Error::from(io::ErrorKind::ConnectionReset));
        assert!(sentence_for(TO, &reset).starts_with("192.168.1.20:8443 could not be reached: "), "{}", sentence_for(TO, &reset));
    }
}
