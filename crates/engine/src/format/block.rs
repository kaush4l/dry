//! format/block.rs: text that a call holds as it is: a program, with quotes, commas, brackets and
//! lines of its own. Nothing in it is read, so nothing in it needs a mark before it.
//!
//! ```text
//! files.edit(app.py, <<<
//! print("one")
//! >>>, <<<
//! print("one, two")
//! >>>)
//! ```
//!
//! It opens with `<<<` at the end of a line, and closes with `>>>` at the start of one. Text that has
//! such a closing mark of its own is written between longer ones, `<<<<` and `>>>>`.

use crate::Error;
use crate::format::toon::after_quoted;

/// How a model is told to write one.
pub const HOW: &str = "Text with quotes, brackets or several lines, as a program has, is written as a block: <<< at the end of the line, the text as it is, then >>> at the start of a line of its own:\nact [name(first, <<<\nprint(\"any text\")\n>>>)]";

const SHORTEST: usize = 3;

pub struct Block<'a> {
    pub text: &'a str,
    /// How long it is with its marks.
    pub length: usize,
}

/// The block that `text` begins with, if it does.
pub fn read(text: &str) -> Result<Option<Block<'_>>, Error> {
    if let Some(block) = in_three_quotes(text) {
        return Ok(Some(block));
    }
    let marks = text.len() - text.trim_start_matches('<').len();
    if marks < SHORTEST {
        return Ok(None);
    }
    // Its text begins on the next line; a model may also begin it, or end it, on the mark's own line.
    let rest = &text[marks..];
    let start = match rest.split_once('\n') {
        Some((line, _)) if line.trim().is_empty() => marks + line.len() + 1,
        _ => marks,
    };
    let close = ">".repeat(marks);
    let end = text[start..].match_indices(&close).map(|(at, _)| start + at).find(|at| closes(text, *at, marks));
    let Some((end, marks)) = end.map(|end| (end, marks)).or_else(|| one_mark_short(text, start, marks)) else {
        return Err(Error::Parse(format!("a block that opens with {} is never closed: write {close} at the start of a line of its own after the text", "<".repeat(marks))));
    };
    let inside = &text[start..end];
    // What stands before the mark on its line is only its indent, unless the text ends there.
    let text = inside.rsplit_once('\n').filter(|(_, indent)| indent.trim().is_empty()).map_or(inside, |(text, _)| text);
    Ok(Some(Block { text, length: end + marks }))
}

/// A text between three quotes, as Python writes one: a model may use them as the marks. A program
/// that only begins with such a text is none: more of it comes after.
fn in_three_quotes(text: &str) -> Option<Block<'_>> {
    const MARK: &str = "\"\"\"";
    let rest = text.strip_prefix(MARK)?;
    let ends = |at: &usize| matches!(rest[at + MARK.len()..].trim_start().chars().next(), None | Some(',' | ')' | ']'));
    let end = rest.match_indices(MARK).map(|(at, _)| at).find(ends)?;
    Some(Block { text: rest[..end].trim_matches('\n'), length: end + 2 * MARK.len() })
}

/// Where a block ends that nothing closes, but for a line that begins `>>)`, or is `>>` and the last:
/// a model that drops one mark there drops it again each time it is told so.
fn one_mark_short(text: &str, start: usize, marks: usize) -> Option<(usize, usize)> {
    let short = format!("\n{}", ">".repeat(marks - 1));
    let mut found = text[start..].match_indices(&short).map(|(at, _)| start + at + 1);
    let ends = |at: &usize| matches!(text[at + marks - 1..].trim_end().chars().next(), None | Some(')'));
    found.find(ends).map(|at| (at, marks - 1))
}

/// Whether the mark at `at` ends the block: only what may come after a part comes after it. So
/// `>>> add(1)`, a line of Python's own, does not.
fn closes(text: &str, at: usize, marks: usize) -> bool {
    let after = &text[at + marks..];
    let begins_line = text[..at].rsplit('\n').next().is_some_and(|before| before.trim().is_empty());
    let ends_line = after.lines().next().is_none_or(|line| line.trim().is_empty());
    let is_longer = after.starts_with('>') || text[..at].ends_with('>');
    !is_longer && (begins_line && ends_line || matches!(after.trim_start().chars().next(), None | Some(',' | ')' | ']')))
}

/// A text as a block, between marks that nothing in it closes.
pub fn write(text: &str) -> String {
    let mut marks = SHORTEST;
    loop {
        let written = format!("{}\n{text}\n{}", "<".repeat(marks), ">".repeat(marks));
        if read(&written).is_ok_and(|block| block.is_some_and(|block| block.length == written.len())) {
            return written;
        }
        marks += 1;
    }
}

/// One part of a call's input.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub text: String,
    /// The text is what was meant, to the letter: it came as a block, or as JSON writes a text. In
    /// any other, a model may have written `\n` for a new line.
    pub exact: bool,
}

impl Part {
    /// The text with its new lines. A model that writes it all on one line writes `\n` for each.
    pub fn lines(&self) -> String {
        if self.exact || self.text.contains('\n') { self.text.clone() } else { self.text.replace("\\n", "\n") }
    }

    fn of(written: &str) -> Result<Self, Error> {
        let written = written.trim();
        if let Some(block) = read(written)? {
            if !written[block.length..].trim().is_empty() {
                return Err(Error::Parse("after a block's >>> comes a comma and the next part, or the call's )".into()));
            }
            return Ok(Part { text: block.text.to_string(), exact: true });
        }
        let quoted = written.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
        match quoted.map(|_| serde_json::from_str::<String>(written)) {
            Some(Ok(text)) => Ok(Part { text, exact: true }),
            _ => Ok(Part { text: quoted.unwrap_or(written).to_string(), exact: false }),
        }
    }
}

/// An input's parts, split at its commas into `most` at the most: the last keeps the commas after it.
pub fn parts(input: &str, most: usize) -> Result<Vec<Part>, Error> {
    let (mut parts, mut rest) = (Vec::new(), input.trim());
    while parts.len() + 1 < most {
        let Some(comma) = first_comma(rest)? else { break };
        parts.push(Part::of(&rest[..comma])?);
        rest = rest[comma + 1..].trim_start();
    }
    parts.push(Part::of(rest)?);
    Ok(parts)
}

/// The comma after the first part, which may be a block, or in quotes.
fn first_comma(text: &str) -> Result<Option<usize>, Error> {
    let past = match read(text)? {
        Some(block) => block.length,
        None if text.starts_with('"') => after_quoted(text, 0).unwrap_or(0),
        None => 0,
    };
    Ok(text[past..].find(',').map(|comma| past + comma))
}

/// Parts that each say which argument they are: `path: app.py`, then on the next line or after a comma
/// `text: …`. None when `input` is not written so from its beginning to its end.
pub fn named(input: &str, args: &[String]) -> Option<Vec<(String, String)>> {
    if let Some(named) = named_in_turn(input, args) {
        return Some(named);
    }
    let (mut named, mut rest) = (Vec::new(), input.trim());
    while !rest.is_empty() {
        let (name, value) = labelled(rest, args)?;
        let goes_on = |at: &usize| labelled(value[at + 1..].trim_start(), args).is_some();
        let past = match read(value.trim_start()).ok()? {
            Some(block) => value.len() - value.trim_start().len() + block.length,
            None => value.match_indices([',', '\n']).map(|(at, _)| at).find(goes_on).unwrap_or(value.len()),
        };
        // A plain value keeps the space its first line begins with: in a program it means something.
        let part = Part::of(&value[..past]).ok()?;
        named.push((name, if part.exact { part.text } else { value[..past].trim_end().to_string() }));
        rest = value[past..].trim_start().trim_start_matches(',').trim_start();
    }
    (!named.is_empty()).then_some(named)
}

/// Whether the input begins by naming one of these arguments: `path: app.py…`.
pub fn begins_named(input: &str, args: &[String]) -> bool {
    labelled(input.trim_start(), args).is_some()
}

/// `path, app.py, text, <<<…>>>`: each argument's name as a part of its own, before its value.
fn named_in_turn(input: &str, args: &[String]) -> Option<Vec<(String, String)>> {
    let parts = parts(input, 2 * args.len()).ok().filter(|parts| args.len() > 1 && parts.len() == 2 * args.len())?;
    let pairs: Vec<(String, String)> = parts.chunks(2).map(|pair| (pair[0].text.clone(), pair[1].text.clone())).collect();
    args.iter().all(|arg| pairs.iter().any(|(name, _)| name == arg)).then_some(pairs)
}

/// `path: app.py` → the argument, and the text from its value on.
fn labelled<'a>(text: &'a str, args: &[String]) -> Option<(String, &'a str)> {
    args.iter().find_map(|arg| {
        let value = text.strip_prefix(arg.as_str())?.trim_start_matches(' ').strip_prefix([':', '='])?;
        Some((arg.clone(), value.strip_prefix(' ').unwrap_or(value)))
    })
}

/// An input that is one block, as its text; any other as it is. One whose end is written wrong,
/// `<<<…>>`, is still all text: nothing else is in the input.
pub fn unwrapped(input: &str) -> String {
    let written = input.trim();
    match read(written) {
        Ok(Some(block)) if block.length == written.len() => block.text.to_string(),
        Err(_) => written.trim_start_matches('<').trim_end_matches('>').trim_matches('\n').to_string(),
        _ => input.to_string(),
    }
}

/// An input for a list of what was done: each long text in it only counted, since it is in the
/// model's own message too. `app.py, <<<12 lines>>>`.
pub fn brief(input: &str) -> String {
    let Ok(parts) = parts(input, usize::MAX) else { return input.to_string() };
    let is_long = |part: &Part| part.exact && part.text.contains('\n');
    if !parts.iter().any(is_long) {
        return input.to_string();
    }
    let brief = |part: &Part| if is_long(part) { format!("<<<{} lines>>>", part.text.lines().count()) } else { part.text.clone() };
    parts.iter().map(brief).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(input: &str, most: usize) -> Vec<String> {
        parts(input, most).unwrap().into_iter().map(|part| part.text).collect()
    }

    #[test]
    fn a_block_ends_only_at_a_closing_line() {
        let python = "\"\"\"\n>>> add(1, 2)\n3\n\"\"\"";
        assert_eq!(texts(&format!("a.py, <<<\n{python}\n>>>"), 2), ["a.py", python]);
        assert_eq!(texts("a.py, <<<\nold\n>>>, <<<\n>>>", 3), ["a.py", "old", ""]);
        assert_eq!(texts("a.py, <<<one\n  two>>>, <<< three >>>", 3), ["a.py", "one\n  two", " three "]);
    }

    #[test]
    fn a_text_between_three_quotes_is_one_and_a_program_that_begins_with_one_is_all_program() {
        assert_eq!(texts("a.md, \"\"\"# One, \"two\"\n(three\n\"\"\", x", 3), ["a.md", "# One, \"two\"\n(three", "x"]);
        let program = "\"\"\"Adds, and more.\"\"\"\nimport os";
        assert_eq!(texts(&format!("a.py, {program}"), 2), ["a.py", program]);
    }

    #[test]
    fn a_mark_that_is_one_short_before_the_calls_end_closes_a_text_nothing_else_does() {
        assert_eq!(read("<<<\nfur: grey\n>>)").unwrap().map(|block| (block.text, block.length)), Some(("fur: grey", 16)));
        // Inside a text that is closed it is only text.
        assert_eq!(read("<<<\none\n>>)\ntwo\n>>>").unwrap().unwrap().text, "one\n>>)\ntwo");
        assert_eq!(texts("ash, <<<\nfur: grey\n>>", 2), ["ash", "fur: grey"]);
        assert!(read("<<<\nfur: grey\n>> 2").is_err());
    }

    #[test]
    fn a_text_that_holds_a_block_is_written_between_longer_marks() {
        let text = "files.write(a, <<<\nx\n>>>)\n";
        let written = write(text);
        assert!(written.starts_with("<<<<\n"), "{written}");
        assert_eq!(texts(&written, 1), [text]);
    }

    #[test]
    fn parts_in_quotes_keep_their_commas_and_the_last_part_keeps_all() {
        assert_eq!(texts(r#""a, b", c, d"#, 2), ["a, b", "c, d"]);
        assert_eq!(texts(r#"a.py, "print(\"hi\")\nx""#, 2), ["a.py", "print(\"hi\")\nx"]);
        assert_eq!(parts(r"page, one\ntwo", 2).unwrap()[1].lines(), "one\ntwo");
        assert_eq!(parts("a.py, <<<\nprint('\\n')\n>>>", 2).unwrap()[1].lines(), r"print('\n')");
    }

    #[test]
    fn parts_that_name_themselves_keep_the_space_their_text_begins_with() {
        let args = ["path", "old", "new"].map(str::to_string);
        let read = |input: &str| named(input, &args).map(|parts| parts.into_iter().map(|(_, text)| text).collect::<Vec<_>>());
        assert_eq!(read("path: a.py\nold:     x = {\n  \"a\": 1, }\nnew: \"a\": 2").unwrap(), ["a.py", "    x = {\n  \"a\": 1, }", "\"a\": 2"]);
        assert_eq!(read("path: \"a.py\", old: <<<\npath: b\n>>>, new: <<<\n>>>").unwrap(), ["a.py", "path: b", ""]);
        assert_eq!(read("a.py, old: x"), None);
    }

    #[test]
    fn what_comes_after_a_block_is_never_taken_for_its_text() {
        assert!(parts("a.py, <<<\nx\n>>>, more", 2).unwrap_err().to_string().contains("after a block"));
        assert_eq!(unwrapped("<<<\nAll 7 pass.\n>>"), "All 7 pass.");
        assert_eq!(brief("a.py, <<<\nx\ny\n>>>"), "a.py, <<<2 lines>>>");
    }
}
