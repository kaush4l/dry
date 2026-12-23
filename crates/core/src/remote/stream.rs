//! The stream of changes: how events are written into `GET /v1/events`
//! (server-sent events) and read back out of it. The server writes with
//! `frame`; both clients, native and browser, read with one `Reader`.
//!
//! What travels is plain text, one field per line, a blank line after each
//! event:
//!
//! ```text
//! retry: 2000
//!
//! event: hello
//! data: {"protocol":1,"name":"Studio Mac","may_start":false,"instances":[...]}
//!
//! event: gone
//! data: {"id":"i2"}
//!
//! : ping
//! ```
//!
//! A line starting with `:` is a comment (the server's "still here"), and
//! `retry:` tells a browser how long to wait before connecting again. A
//! reader skips both.
//!
//! Bytes arrive in chunks that may end anywhere: in the middle of a line,
//! or in the middle of one character. So the reader keeps the bytes of an
//! unfinished line, and turns a line into text only once it is whole.
//!
//! A reader keeps at most `MOST_LINE` bytes of one line, and of one event's
//! data, so a server that never ends a line cannot fill the client's
//! memory. What is too long is dropped, and the reader gives back a
//! `too_long` pair in its place, which `Event::read` turns into a sentence.

use super::Event;

/// What the server sends first: wait 2 seconds before connecting again.
pub const RETRY: &str = "retry: 2000\n\n";

/// What the server sends after 15 seconds of quiet, so a client knows the
/// connection still lives. A reader skips it.
pub const PING: &str = ": ping\n\n";

/// The most bytes a reader keeps of one line, or of one event's data. A
/// whole instance with its run is about 1 MB at most, so this leaves room.
pub const MOST_LINE: usize = 8 * 1024 * 1024;

/// The name of the pair a reader gives back for a line or an event that
/// was too long and was dropped. Its data is the sentence saying so.
pub const TOO_LONG: &str = "too_long";

/// One event as it is written into the stream: its name, its data, a blank line.
pub fn frame(event: &Event) -> String {
    match event.data() {
        Ok(data) => format!("event: {}\ndata: {data}\n\n", event.name()),
        // Writing these plain structs as JSON does not fail (every key is
        // text). Should it ever, the client gets a comment saying so, which
        // it skips, and the stream goes on.
        Err(problem) => format!(": {problem}\n\n"),
    }
}

/// Reads events out of the stream's bytes, chunk by chunk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reader {
    /// The bytes of a line whose end has not arrived yet.
    unfinished: Vec<u8>,
    /// The name from the current event's `event:` line; empty until one comes.
    name: String,
    /// The current event's `data:` lines so far.
    data: Vec<String>,
    /// How many bytes `data` holds.
    data_size: usize,
    /// The current line grew past `MOST_LINE`: its bytes are dropped until it ends.
    skipping: bool,
    /// The current event's data grew past `MOST_LINE`: it is dropped when it ends.
    dropping: bool,
}

impl Reader {
    pub fn new() -> Reader {
        Reader::default()
    }

    /// Take the next chunk of bytes; give back each event it completed, as
    /// its name and its data. An event with no `event:` line is named
    /// `message`, as in every browser. Turn each pair into an `Event` with
    /// `Event::read`.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(String, String)> {
        let mut events = Vec::new();
        for &byte in bytes {
            if byte != b'\n' {
                self.keep(byte);
                continue;
            }
            if self.skipping {
                self.skipping = false;
                events.push(too_long("A line of the stream"));
                continue;
            }
            // (`std::mem::take`: hands over the line's bytes and leaves an
            // empty list in their place.)
            let line_bytes = std::mem::take(&mut self.unfinished);
            if let Some(event) = self.line(&line_bytes) {
                events.push(event);
            }
        }
        events
    }

    /// Keep one byte of the current line, unless the line is past `MOST_LINE`.
    fn keep(&mut self, byte: u8) {
        if self.skipping {
            return;
        }
        if self.unfinished.len() >= MOST_LINE {
            self.unfinished = Vec::new();
            self.skipping = true;
            return;
        }
        self.unfinished.push(byte);
    }

    /// One whole line. A blank line ends an event: it is given back when it
    /// had data.
    fn line(&mut self, bytes: &[u8]) -> Option<(String, String)> {
        // A server may end its lines with `\r\n`; the `\r` is dropped.
        let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        // A line is whole, so its characters are too; only bytes that are
        // not text at all are replaced (with `�`), never refused.
        let line = String::from_utf8_lossy(bytes);
        if line.is_empty() {
            return self.finish();
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line.as_ref(), ""),
        };
        match field {
            "event" => self.name = value.to_string(),
            "data" => self.add_data(value),
            // `retry`, `id`, and any field a later server adds.
            _ => {}
        }
        None
    }

    /// Add one `data:` line to the current event, unless its data is past `MOST_LINE`.
    fn add_data(&mut self, value: &str) {
        if self.dropping {
            return;
        }
        if self.data_size + value.len() > MOST_LINE {
            self.data = Vec::new();
            self.data_size = 0;
            self.dropping = true;
            return;
        }
        self.data_size += value.len();
        self.data.push(value.to_string());
    }

    /// The event that a blank line ends, when it had data, and a clean start for the next.
    fn finish(&mut self) -> Option<(String, String)> {
        let name = std::mem::take(&mut self.name);
        let data = std::mem::take(&mut self.data);
        self.data_size = 0;
        if self.dropping {
            self.dropping = false;
            return Some(too_long(&format!("The data of one {name} event")));
        }
        if data.is_empty() {
            return None;
        }
        let name = if name.is_empty() { "message".to_string() } else { name };
        // Several `data:` lines make one data, joined by line ends.
        Some((name, data.join("\n")))
    }
}

/// The pair given back in place of what was too long and dropped.
fn too_long(what: &str) -> (String, String) {
    let most = MOST_LINE / (1024 * 1024);
    (TOO_LONG.to_string(), format!("{what} was longer than {most} MB and was dropped."))
}

#[cfg(test)]
mod tests {
    use super::super::{Event, Gone, Problem, Code};
    use super::*;

    fn gone(id: &str) -> Event {
        Event::Gone(Gone { id: id.into() })
    }

    /// Every pair the reader gives, read into events.
    fn events(pairs: Vec<(String, String)>) -> Vec<Event> {
        let mut events = Vec::new();
        for (name, data) in pairs {
            if let Some(event) = Event::read(&name, &data).unwrap() {
                events.push(event);
            }
        }
        events
    }

    #[test]
    fn an_events_frame_reads_back_as_the_same_event() {
        let bye = Event::Bye(Problem::new(Code::NotPaired, "This device was removed on the server."));
        let text = format!("{RETRY}{}{PING}{}", frame(&gone("i2")), frame(&bye));
        let mut reader = Reader::new();
        assert_eq!(events(reader.feed(text.as_bytes())), [gone("i2"), bye]);
    }

    #[test]
    fn a_frame_split_into_small_chunks_reads_the_same() {
        let text = frame(&gone("i2")) + &frame(&gone("i3"));
        let mut reader = Reader::new();
        let mut read = Vec::new();
        for chunk in text.as_bytes().chunks(3) {
            read.extend(events(reader.feed(chunk)));
        }
        assert_eq!(read, [gone("i2"), gone("i3")]);
    }

    #[test]
    fn a_character_split_across_two_chunks_reads_whole() {
        let text = frame(&gone("café-ü"));
        let bytes = text.as_bytes();
        // The `é` takes two bytes; cut between them.
        let cut = text.find('é').unwrap() + 1;
        let mut reader = Reader::new();
        assert!(reader.feed(&bytes[..cut]).is_empty());
        assert_eq!(events(reader.feed(&bytes[cut..])), [gone("café-ü")]);
    }

    #[test]
    fn lines_ending_in_crlf_read_the_same() {
        let text = frame(&gone("i2")).replace('\n', "\r\n");
        let mut reader = Reader::new();
        assert_eq!(events(reader.feed(text.as_bytes())), [gone("i2")]);
    }

    #[test]
    fn an_unknown_event_is_skipped_and_the_next_one_read() {
        let text = format!("event: tail\ndata: {{}}\n\n{}", frame(&gone("i2")));
        let mut reader = Reader::new();
        assert_eq!(events(reader.feed(text.as_bytes())), [gone("i2")]);
    }

    #[test]
    fn a_line_with_no_end_does_not_grow_past_the_most() {
        let mut reader = Reader::new();
        let chunk = vec![b'x'; 1024 * 1024];
        for _ in 0..9 {
            assert!(reader.feed(&chunk).is_empty());
        }
        assert!(reader.unfinished.len() <= MOST_LINE);
        let read = reader.feed(format!("\n\n{}", frame(&gone("i2"))).as_bytes());
        assert_eq!(read[0].0, TOO_LONG);
        assert_eq!(Event::read(&read[0].0, &read[0].1), Err("A line of the stream was longer than 8 MB and was dropped.".to_string()));
        assert_eq!(events(read[1..].to_vec()), [gone("i2")]);
    }

    #[test]
    fn data_lines_with_no_blank_line_do_not_grow_past_the_most() {
        let mut reader = Reader::new();
        let line = format!("data: {}\n", "x".repeat(1024 * 1024));
        assert!(reader.feed(b"event: instance\n").is_empty());
        for _ in 0..9 {
            assert!(reader.feed(line.as_bytes()).is_empty());
        }
        assert!(reader.data_size <= MOST_LINE);
        let read = reader.feed(b"\n");
        assert_eq!(read, [(TOO_LONG.to_string(), "The data of one instance event was longer than 8 MB and was dropped.".to_string())]);
    }

    #[test]
    fn several_data_lines_join_and_an_unnamed_event_is_a_message() {
        let mut reader = Reader::new();
        let read = reader.feed(b"data: one\ndata:two\n\nevent: empty\n\n");
        assert_eq!(read, [("message".to_string(), "one\ntwo".to_string())]);
    }
}
