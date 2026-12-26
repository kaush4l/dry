//! shown.rs: what shows that something is made. A "seen when" that is written with these keys is looked at by the
//! code, in the folder where the work is; the word of who made it does not tick it.
//!
//! ```text
//! says(python3 test.py): OK        the command ends with 0, and writes this
//! ran(python3 test.py)             the command ends with 0
//! holds(index.html): <h1>          this stands in the file
//! exists(README.md)                there is such a file
//! lines(app.py): 200               it has no more lines than that
//! looked(390)                      the page was looked at that wide, and nothing was wrong with the look
//! not holds(app.py): TODO          the other way round
//! a + b                            both
//! ```
//!
//! Anything else is words for a reader: then what is made counts as said, and is told so.

use engine::Called;
use engine::format::block;

use super::list::one_line;
use crate::Work;
use crate::folder::{Home, Look};
use crate::quest::watch::short;

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// By a tool of the code's own: what it saw.
    Shown(String),
    /// The code cannot see it itself: the last words of who made it, or a page that no browser drew.
    OnlySaid(String),
    Fails(String),
}

#[derive(Debug, Clone, PartialEq)]
struct Proof {
    is_not: bool,
    of: Of,
}

#[derive(Debug, Clone, PartialEq)]
enum Of {
    Says(String, String),
    Holds(String, String),
    Exists(String),
    Lines(String, usize),
    Looked(u32),
}

const KEYS: [&str; 6] = ["says", "ran", "holds", "exists", "lines", "looked"];
/// How much of what a command wrote stands in a tick.
const SEEN: usize = 160;

/// The proofs that this is written with; none where it is words for a reader; or what is wrong with how it is written.
fn read(when: &str) -> Result<Option<Vec<Proof>>, String> {
    let (mut rest, mut proofs) = (when.trim(), Vec::new());
    while !rest.is_empty() {
        let (is_not, bare) = rest.strip_prefix("not ").map_or((false, rest), |bare| (true, bare.trim_start()));
        let Some((key, after)) = KEYS.iter().find_map(|key| Some((*key, bare.strip_prefix(key)?.strip_prefix('(')?))) else {
            return if proofs.is_empty() { Ok(None) } else { Err(format!("{}: after a + comes one of {}", short(bare, 40), KEYS.join(", "))) };
        };
        let end = closes(after).ok_or_else(|| format!("{key}(…) is not closed"))?;
        let (of, after) = (after[..end].trim().trim_matches('`').to_string(), after[end + 1..].trim_start());
        let (words, next) = match after.strip_prefix(':') {
            Some(words) => words.split_once(" + ").unwrap_or((words, "")),
            None => ("", after.strip_prefix('+').unwrap_or(after)),
        };
        let words = words.trim().trim_matches(['"', '`']).to_string();
        if of.is_empty() {
            return Err(format!("{key}(): say of what"));
        }
        let needs = |what: &str| if words.is_empty() { Err(format!("{key}({of}) has {what} after a colon")) } else { Ok(words.clone()) };
        let of = match key {
            "says" => Of::Says(of.clone(), needs("the words it is to write")?),
            "ran" => Of::Says(of, String::new()),
            "holds" => Of::Holds(of.clone(), needs("the words that are to stand in it")?),
            "exists" => Of::Exists(of),
            "lines" => Of::Lines(of.clone(), needs("a number")?.parse().map_err(|_| format!("lines({of}) has a number after a colon"))?),
            _ => Of::Looked(of.trim_end_matches("px").parse().map_err(|_| format!("looked({of}): a width in px, looked(390)"))?),
        };
        proofs.push(Proof { is_not, of });
        rest = next.trim();
    }
    Ok(Some(proofs).filter(|proofs| !proofs.is_empty()))
}

/// Where the bracket ends that is open: a command may have some of its own.
fn closes(text: &str) -> Option<usize> {
    let mut open = 1;
    text.char_indices().find(|(_, letter)| {
        open += match letter { '(' => 1, ')' => -1, _ => 0 };
        open == 0
    }).map(|(at, _)| at)
}

/// Whether the code can hold it against the folder; an error where it means to and is written wrong.
pub fn is_proof(when: &str) -> Result<bool, String> {
    read(when).map(|proofs| proofs.is_some())
}

/// Looks whether it is so, in this folder. `calls`: those of who made it, for a look at a page, which only it can take;
/// `words`: what it said.
pub(crate) async fn shown(when: &str, home: &Home, by: &str, calls: &[Called], words: &str) -> Verdict {
    let proofs = match read(when) {
        Err(why) => return Verdict::Fails(why),
        Ok(None) => return Verdict::OnlySaid(short(&one_line(words), SEEN)),
        Ok(Some(proofs)) => proofs,
    };
    let (mut seen, mut is_seen) = (Vec::new(), true);
    for proof in proofs {
        let came = proof.of.looks(home, by, calls).await;
        match (came, proof.is_not) {
            (Ok(Saw::It(what)), false) | (Err(what), true) => seen.push(what),
            (Ok(Saw::NotDrawn(what)), _) => {
                is_seen = false;
                seen.push(what);
            }
            (Err(why), false) => return Verdict::Fails(why),
            (Ok(Saw::It(what)), true) => return Verdict::Fails(format!("that should not be: {what}")),
        }
    }
    if is_seen { Verdict::Shown(seen.join("; ")) } else { Verdict::OnlySaid(seen.join("; ")) }
}

/// What a look gave.
enum Saw {
    It(String),
    /// A page answered, and nobody has seen how it looks.
    NotDrawn(String),
}

impl Of {
    async fn looks(&self, home: &Home, by: &str, calls: &[Called]) -> Result<Saw, String> {
        let seen = match self {
            Of::Says(command, words) => {
                let run = Work::Run { folder: home.folder(), command: command.clone(), by: by.to_string() };
                let wrote = home.ask(run).await.map(|said| said.words).map_err(|why| format!("{command}: {}", end_of(&why)))?;
                let has = words.is_empty() || wrote.to_lowercase().contains(&words.to_lowercase());
                if has { format!("{command}: {}", end_of(&wrote)) } else { return Err(format!("{command} does not say {words:?}: {}", end_of(&wrote))) }
            }
            Of::Holds(file, words) => {
                let text = text_of(home, file).await?;
                if text.contains(words.as_str()) { format!("{file} holds {words:?}") } else { return Err(format!("{words:?} does not stand in {file}")) }
            }
            Of::Exists(file) => text_of(home, file).await.map(|_| format!("{file} is there"))?,
            Of::Lines(file, most) => {
                let lines = text_of(home, file).await?.lines().count();
                if lines <= *most { format!("{file} has {lines} lines") } else { return Err(format!("{file} has {lines} lines, more than {most}")) }
            }
            Of::Looked(width) => {
                let is_it = |call: &&Called| call.name == "preview.look" && !call.has_failed() && block::parts(&call.input, 2).ok().and_then(|parts| parts.get(1)?.text.trim().trim_end_matches("px").parse().ok()) == Some(*width);
                // (Of several looks the last counts: the page was changed in between.)
                let call = calls.iter().rfind(is_it).ok_or_else(|| format!("nobody looked at the page {width} wide: preview.look(/, {width})"))?;
                if call.result.contains("No browser drew") {
                    return Ok(Saw::NotDrawn(format!("the page answered, and was read as text: no browser drew it {width} wide")));
                }
                format!("the page was looked at {width} wide")
            }
        };
        Ok(Saw::It(seen))
    }
}

async fn text_of(home: &Home, file: &str) -> Result<String, String> {
    let look = Work::Look { folder: home.folder(), expanded: Vec::new(), open: vec![file.to_string()], needs: Some(file.to_string()) };
    let came = home.ask(look).await?;
    let look: Look = serde_json::from_str(&came.words).map_err(|problem| format!("{file}: {problem}"))?;
    match look.files.into_iter().next() {
        Some(text) if text.problem.is_none() => Ok(text.text),
        Some(text) => Err(format!("{file}: {}", text.problem.unwrap_or_default())),
        None => Err(format!("{file} is not there")),
    }
}

/// The last of what a command wrote, on one line, without how it ended where that was well.
pub fn end_of(wrote: &str) -> String {
    let bare = one_line(wrote.trim_end().trim_end_matches("[exit 0]"));
    let over = bare.chars().count().saturating_sub(SEEN);
    if over == 0 { bare } else { format!("… {}", bare.chars().skip(over).collect::<String>()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(command: &str, words: &str) -> Proof {
        Proof { is_not: false, of: Of::Says(command.into(), words.into()) }
    }

    #[test]
    fn each_key_is_read_with_brackets_in_a_command_and_words_for_a_reader_are_no_proof() {
        assert_eq!(read("says(python3 -c 'print(1 + 2)'): 3").unwrap(), Some(vec![says("python3 -c 'print(1 + 2)'", "3")]));
        let several = read("ran(python3 test.py) + holds(a.html): <h1> + not holds(a.py): TODO + lines(a.py): 90 + looked(390px)").unwrap().unwrap();
        assert_eq!(several.len(), 5);
        assert_eq!((several[0].clone(), several[2].is_not, &several[4].of), (says("python3 test.py", ""), true, &Of::Looked(390)));
        assert_eq!(read("the page counts down").unwrap(), None);
        assert_eq!(read("").unwrap(), None);
        for (wrong, why) in [("says(a.py)", "the words"), ("ran(a.py", "not closed"), ("lines(a): many", "a number"), ("ran(a) + it works", "after a +"), ("looked(wide)", "a width")] {
            assert!(read(wrong).unwrap_err().contains(why), "{wrong}");
        }
    }
}
