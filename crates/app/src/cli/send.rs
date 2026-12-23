//! `dry send` and `dry key`: type into a session, or say words to an
//! instance.
//!
//! ```text
//!   dry send shell-1 'echo hi'       ──► "echo hi" + Return ──► POST /v1/sessions/shell-1/keys ──► the pty
//!   dry send shell-1 ls --no-return  ──► "ls" alone
//!   dry key  shell-1 ctrl-c enter    ──► 0x03 0x0d (the bytes `parse.rs` took from the one table of keys)
//!   dry send helper-1 'say hi'       ──► tool say_to_instance: the words, whole
//! ```
//!
//! A text is typed as the keyboard would type it: its bytes, each line end
//! as a Return (`keys::paste`, without the marks of a paste), and a
//! Return after it. More than the server takes at once (48 KB) is sent in
//! parts, in order.
//!
//! With `--json` the result is the host's own `{"done":"Typed."}`.

use std::path::Path;

use dry_client::LocalHost;
use dry_core::remote::{Done, Keys, MOST_KEYS};
use dry_core::terminal::keys;
use dry_core::terminal::{Held, Key, Modes};
use serde_json::json;

use super::reach::{self, Kind};
use super::{Failed, Says};

/// Type `text` into the session `id`, or say it to the instance `id`.
pub fn send(host: &LocalHost, folder: &Path, id: &str, text: &str, no_return: bool, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let done = match reach::kind_of(host, id)? {
        Kind::Session => type_into(host, id, &typed(text, no_return))?,
        Kind::Instance if no_return => return Err(Failed::refused(format!("{id} is an instance: words are said to it whole, so --no-return means nothing for it."))),
        Kind::Instance => Done { done: reach::said(host, folder, "say_to_instance", json!({ "id": id, "words": text }))? },
    };
    say(&done, as_json, says)
}

/// Press keys in the session `id`: `bytes` are what they send.
pub fn key(host: &LocalHost, id: &str, bytes: &[u8], as_json: bool, says: &mut Says) -> Result<(), Failed> {
    match reach::kind_of(host, id)? {
        Kind::Session => say(&type_into(host, id, bytes)?, as_json, says),
        Kind::Instance => Err(Failed::refused(format!("{id} is an instance: it has no keys to press. Say words to it with `dry send`."))),
    }
}

fn say(done: &Done, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    match as_json {
        true => says.json(done),
        false => says.line(&done.done),
    }
}

/// A text as the keyboard types it, with the Return after it unless that
/// was left off.
fn typed(text: &str, no_return: bool) -> Vec<u8> {
    let mut bytes = keys::paste(text, false);
    if !no_return {
        bytes.extend(keys::bytes(Key::Enter, Held::default(), &Modes::default()));
    }
    bytes
}

/// Type bytes into a session, in parts the server takes, in order. Gives
/// what the server said to the last part.
fn type_into(host: &LocalHost, id: &str, bytes: &[u8]) -> Result<Done, Failed> {
    let mut done = Done { done: "Nothing to type.".to_string() };
    for part in bytes.chunks(MOST_KEYS) {
        let keys = serde_json::to_value(Keys { bytes: part.to_vec() }).map_err(|problem| Failed::refused(format!("The keys could not be written: {problem}")))?;
        done = reach::post(host, &format!("/v1/sessions/{id}/keys"), &keys)?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_typed_with_a_return_after_it_unless_left_off() {
        assert_eq!(typed("echo hi", false), b"echo hi\r");
        assert_eq!(typed("echo hi", true), b"echo hi");
        // A Return alone.
        assert_eq!(typed("", false), b"\r");
        // Each line end is a Return, as the Enter key sends it.
        assert_eq!(typed("one\ntwo\r\nthree", false), b"one\rtwo\rthree\r");
        // What is not ASCII goes as its bytes; no paste marks are added.
        assert_eq!(typed("é", true), "é".as_bytes());
        assert!(!typed("x", false).starts_with(b"\x1b["));
    }
}
