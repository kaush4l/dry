//! Listening and speaking as a plug: a model implements one of two traits, and is a program the app runs. The app
//! knows neither the model nor what can be set of it: the model says that itself (docs/plugs.md).
//!
//! ```text
//!   your program                                                     the app
//!   impl Listens  begin(options) · take(sound) · end()  ──► words    Program::start(line)
//!   impl Speaks   say(words, options)                   ──► sound      .begin .sound .end · .say
//!   listens(ABOUT, …) or speaks(ABOUT, …) in `main`  ◄── frames ──►  over its standard input and output
//! ```
//!
//! | file | what |
//! |---|---|
//! | `lib.rs` | the two traits, and what goes over the wire |
//! | `serve.rs` | the model's side: a program out of a trait |
//! | `program.rs` | the app's side: such a program, started and asked |
//! | `bin/dry-plug-example.rs` | one of each, with no model in it, to begin from |

mod program;
mod serve;

pub use program::{Problem, Program};
pub use serve::{listens, speaks};

use std::io::{self, BufRead, Write};

use serde_json::{Map, Value};

/// What is set of a model, by the keys it gave its own `## parameter`s, and `language` (`en-US`). A number is a
/// number and a switch a bool; what the person left alone and has no default is not there.
pub type Options = Map<String, Value>;

/// Words of the phrase that is being said: all of it each time. Final: they change no more, and the next words are
/// another phrase's.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub words: String,
    pub is_final: bool,
}

/// A model that turns sound into words while it is said. It finds the pauses itself.
pub trait Listens {
    /// Someone begins to speak. Nothing said before counts any more.
    fn begin(&mut self, options: &Options) -> Result<(), String>;

    /// New sound, -1 to 1, as many samples a second as the program said. While this works, what comes is kept, and
    /// is given together the next time: one that is slow is asked less often.
    fn take(&mut self, sound: &[f32], tell: &mut dyn FnMut(Words)) -> Result<(), String>;

    /// Nothing more is said: the last words, as final ones.
    fn end(&mut self, tell: &mut dyn FnMut(Words)) -> Result<(), String>;
}

/// A model that turns words into sound.
pub trait Speaks {
    /// Give the sound of these words, in pieces as it is made. Once `give` says no, nobody listens any more: stop.
    fn say(&mut self, words: &str, options: &Options, give: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), String>;
}

/// The most sound one frame may hold, in bytes: five minutes. More is a mistake.
const MOST: usize = 24_000 * 2 * 300;

/// One message: a line of JSON, and after it the sound, when there is some (`"bytes"` says how much; 16 bit, one
/// channel, the low byte first).
#[derive(Clone, Debug, PartialEq)]
struct Frame {
    says: Value,
    sound: Vec<f32>,
}

fn write(to: &mut dyn Write, mut says: Value, sound: &[f32]) -> io::Result<()> {
    if !sound.is_empty() {
        says["bytes"] = Value::from(sound.len() * 2);
    }
    let mut frame = says.to_string().into_bytes();
    frame.push(b'\n');
    frame.extend(sound.iter().flat_map(|sample| ((sample.clamp(-1., 1.) * 32_767.) as i16).to_le_bytes()));
    to.write_all(&frame)?;
    to.flush()
}

/// The next message; none: the other side is gone.
fn read(from: &mut dyn BufRead) -> io::Result<Option<Frame>> {
    let mut line = String::new();
    if from.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let wrong = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
    let says: Value = serde_json::from_str(&line).map_err(|_| wrong(format!("a line that is no message: {}", line.trim().chars().take(80).collect::<String>())))?;
    let bytes = says["bytes"].as_u64().unwrap_or(0) as usize;
    if bytes > MOST {
        return Err(wrong(format!("{bytes} bytes of sound in one message")));
    }
    let mut sound = vec![0; bytes];
    from.read_exact(&mut sound)?;
    Ok(Some(Frame { says, sound: sound.as_chunks().0.iter().map(|&two| i16::from_le_bytes(two) as f32 / 32_768.).collect() }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_message_is_read_as_it_was_written_with_its_sound() {
        let mut wire = Vec::new();
        write(&mut wire, json!({ "do": "sound" }), &[0., 0.5, -1.]).unwrap();
        write(&mut wire, json!({ "do": "end", "words": "two\nlines" }), &[]).unwrap();
        let mut wire = &wire[..];
        let first = read(&mut wire).unwrap().unwrap();
        assert_eq!(first.says["do"], "sound");
        assert!((first.sound[1] - 0.5).abs() < 0.001 && first.sound.len() == 3);
        assert_eq!(read(&mut wire).unwrap().unwrap().says["words"], "two\nlines");
        assert_eq!(read(&mut wire).unwrap(), None);
    }

    #[test]
    fn what_is_no_message_or_too_much_is_refused() {
        assert!(read(&mut &b"Loading weights...\n"[..]).unwrap_err().to_string().contains("Loading weights"));
        assert!(read(&mut &b"{\"bytes\": 99999999999}\n"[..]).is_err());
        assert!(read(&mut &b"{\"bytes\": 4}\nab"[..]).is_err(), "it ended in the middle");
    }
}
