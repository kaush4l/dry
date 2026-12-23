//! `dry follow` and `dry events`: the two commands that stay, and say
//! things as they happen on the host, until it is over or Ctrl-C.
//!
//! ```text
//!   dry follow shell-1 ──► GET /v1/sessions/shell-1/output  (server-sent events)
//!        screen {repaint}  ──► the bytes that paint its screen as it is   ┐ written to stdout as they are:
//!        bytes  {bytes}    ──► what its program wrote since               ┘ in a terminal, the program, live
//!        ended             ──► done, exit code 0
//!        bye    {error}    ──► the host's sentence, exit code 1
//!
//!   dry events ──► GET /v1/events ──► {"event":"session","data":{…}}   a line for each event, as it comes
//! ```
//!
//! `follow` only reads: nothing typed here reaches the session, and its
//! size is not changed, so it shows the program as it is only in a
//! terminal as large as the session's. With `--json` it prints the
//! stream's events themselves, a line each, bytes as base64.
//!
//! A line is `{"event":<name>,"data":<the event's data>}`: the name and the
//! data of the host's own stream, as its server writes them. Its comments
//! (the "still here" every 15 seconds) are not events, and are not printed.
//!
//! A host that stops ends every stream with it, without a last word. What
//! is said then depends on whether a host still answers: none does, and
//! the host stopped (exit code 3, as for any command with no host); one
//! does, and only the stream broke (exit code 1).
//!
//! Ctrl-C ends this program as the system ends any: nothing is caught. A
//! terminal left in the state a full-screen program put it in (followed,
//! then interrupted) is put right with `reset`.

use std::io::Read;
use std::path::Path;

use dry_client::LocalHost;
use dry_core::remote::{Output, Reader};
use serde_json::{Value, json};

use super::reach::{self, Kind};
use super::{Failed, Says, serve};

/// How many bytes of a stream are read at a time.
const CHUNK: usize = 16 * 1024;

/// How reading a stream stopped.
#[derive(Clone, Debug, PartialEq)]
enum Stopped {
    /// Whoever took the events said it is over.
    Over,
    /// The stream ended from the host's side: cleanly (`None`), or broken
    /// off, with what the connection said of it.
    ByTheHost(Option<String>),
}

/// Print each change the host tells of, a JSON line each, until the
/// stream ends (it does when the host stops) or Ctrl-C.
pub fn events(host: &LocalHost, folder: &Path, says: &mut Says) -> Result<(), Failed> {
    let stream = host.stream("/v1/events").map_err(Failed::refused)?;
    match each_event(stream, |name, data| says.line(&line(name, data)).map(|()| true))? {
        Stopped::Over => Ok(()),
        Stopped::ByTheHost(why) => Err(ended_by_the_host(folder, "there are no more events", why)),
    }
}

/// What is said when a stream ended from the host's side: the host
/// stopped (none answers for the folder now), or the stream alone broke.
fn ended_by_the_host(folder: &Path, so: &str, why: Option<String>) -> Failed {
    match (serve::answering(folder), why) {
        (None, _) => Failed::no_host(format!("The host of the state in {} stopped: {so}.", folder.display())),
        (Some(_), Some(why)) => Failed::refused(format!("The stream from the host broke ({why}): {so}.")),
        (Some(_), None) => Failed::refused(format!("The host ended the stream: {so}.")),
    }
}

/// Write what the session `id`'s program writes, as it comes, until the
/// program ends.
pub fn follow(host: &LocalHost, folder: &Path, id: &str, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    if reach::kind_of(host, id)? == Kind::Instance {
        return Err(Failed::refused(format!("{id} is an instance: it has no terminal to follow. `dry read {id}` gives its run, and `dry events` its changes.")));
    }
    let stream = host.stream(&format!("/v1/sessions/{id}/output")).map_err(Failed::refused)?;
    let stopped = each_event(stream, |name, data| {
        if as_json {
            says.line(&line(name, data))?;
        }
        match Output::read(name, data).map_err(Failed::refused)? {
            Some(Output::Screen(painted)) if !as_json => says.bytes(&painted.repaint)?,
            Some(Output::Bytes(wrote)) if !as_json => says.bytes(&wrote.bytes)?,
            Some(Output::Ended(_)) => return Ok(false),
            Some(Output::Bye(problem)) => return Err(Failed::refused(problem.error)),
            // Printed above as a line, or an event this version does not know.
            Some(Output::Screen(_) | Output::Bytes(_)) | None => {}
        }
        Ok(true)
    })?;
    match stopped {
        Stopped::Over => Ok(()),
        Stopped::ByTheHost(why) => Err(ended_by_the_host(folder, &format!("{id} is followed no more, though its program had not ended"), why)),
    }
}

/// Read a stream of server-sent events to its end, giving each event's
/// name and data to `on`, which says whether to go on.
// (`impl FnMut(&str, &str) -> …`: a small function passed in, called once
// for each event; it may change what it holds, as a Java lambda that
// writes to a field.)
fn each_event(mut stream: impl Read, mut on: impl FnMut(&str, &str) -> Result<bool, Failed>) -> Result<Stopped, Failed> {
    let mut reader = Reader::new();
    let mut chunk = vec![0u8; CHUNK];
    loop {
        let count = match stream.read(&mut chunk) {
            Ok(0) => return Ok(Stopped::ByTheHost(None)),
            Ok(count) => count,
            Err(problem) => return Ok(Stopped::ByTheHost(Some(problem.to_string()))),
        };
        for (name, data) in reader.feed(&chunk[..count]) {
            if !on(&name, &data)? {
                return Ok(Stopped::Over);
            }
        }
    }
}

/// One event as a JSON line: its name, and its data as the JSON it is.
/// Data that is no JSON (a line the reader dropped as too long, with the
/// sentence saying so) is given as text.
fn line(name: &str, data: &str) -> String {
    let data = serde_json::from_str::<Value>(data).unwrap_or_else(|_| Value::String(data.to_string()));
    json!({ "event": name, "data": data }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::remote::{Over, Painted, Wrote};

    /// A stream that gives its bytes a few at a time, as a network does.
    struct InPieces(Vec<u8>, usize);

    impl Read for InPieces {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let count = self.0.len().min(self.1).min(into.len());
            into[..count].copy_from_slice(&self.0[..count]);
            self.0.drain(..count);
            Ok(count)
        }
    }

    #[test]
    fn an_event_is_one_json_line_with_its_name_and_its_data_as_it_is() {
        assert_eq!(line("session_gone", r#"{"id":"shell-1"}"#), r#"{"event":"session_gone","data":{"id":"shell-1"}}"#);
        assert_eq!(line("too_long", "A line of the stream was too long."), r#"{"event":"too_long","data":"A line of the stream was too long."}"#);
    }

    #[test]
    fn a_stream_the_host_ended_says_that_the_host_stopped_when_none_answers_now() {
        let folder = std::env::temp_dir().join(format!("dry-cli-streams-none-{}", std::process::id()));
        let stopped = ended_by_the_host(&folder, "there are no more events", Some("Peer disconnected".into()));
        assert_eq!(stopped, Failed::no_host(format!("The host of the state in {} stopped: there are no more events.", folder.display())));
        assert_eq!(stopped.code, crate::cli::NO_HOST);
    }

    #[test]
    fn a_stream_is_read_event_by_event_however_its_bytes_arrive_until_it_is_over() {
        let frames = [
            Output::Screen(Painted { columns: 80, lines: 24, seq: 3, repaint: b"$ ".to_vec() }).frame(),
            ": ping\n\n".to_string(),
            Output::Bytes(Wrote { seq: 9, bytes: b"echo hi\r\n".to_vec() }).frame(),
            Output::Ended(Over { seq: 9 }).frame(),
            Output::Bytes(Wrote { seq: 12, bytes: b"never read".to_vec() }).frame(),
        ];
        let mut written = Vec::new();
        let stopped = each_event(InPieces(frames.concat().into_bytes(), 7), |name, data| {
            match Output::read(name, data).unwrap().unwrap() {
                Output::Screen(painted) => written.extend(painted.repaint),
                Output::Bytes(wrote) => written.extend(wrote.bytes),
                Output::Ended(_) => return Ok(false),
                Output::Bye(_) => unreachable!(),
            }
            Ok(true)
        });
        assert_eq!((stopped, written.as_slice()), (Ok(Stopped::Over), &b"$ echo hi\r\n"[..]));
        // A stream the host ends is said to have ended so; a refusal from
        // whoever takes the events ends the reading with it.
        assert_eq!(each_event(InPieces(b": ping\n\n".to_vec(), 3), |_, _| Ok(true)), Ok(Stopped::ByTheHost(None)));
        let refused = each_event(InPieces(frames[0].clone().into_bytes(), 100), |_, _| Err(Failed::refused("no")));
        assert_eq!(refused, Err(Failed::refused("no")));
    }
}
