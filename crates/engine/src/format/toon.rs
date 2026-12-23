//! format/toon.rs: each key on a line of its own, no colon, its values in brackets.
//!
//! ```text
//! think ["17 given, so step down once"]
//! act [count_down(17)]
//! ```
//!
//! A comma outside quotes and outside ( ) separates values, so `reply(16, then 15)` stays one value.
//! A value with quotes only inside it is kept whole. Text with quotes, brackets and lines of its own,
//! as a program has, is written as a block (`format/block.rs`): nothing in it is read.

use crate::Error;
use crate::format::{Format, Values, block, key_lines};

pub struct Toon;

impl Format for Toon {
    fn instructions(&self, keys: &[(String, String)]) -> String {
        let like = keys.iter().map(|(key, _)| format!("{key} []")).collect::<Vec<_>>().join("\n");
        format!(
            "Answer with every key, in this order, each on a line of its own, written key [] with its values inside the brackets, separated by commas. A value that holds a comma goes in quotes. One value or many. Nothing else. The keys:\n{}\nLike this:\n{like}\n{}",
            key_lines(keys),
            block::HOW
        )
    }

    fn parse(&self, keys: &[String], words: &str) -> Result<Values, Error> {
        keys.iter().enumerate().map(|(n, key)| value_of(words, key, keys.get(n + 1)).map(|items| (key.clone(), items))).collect()
    }

    fn write(&self, values: &Values) -> String {
        let line = |(key, items): &(String, Vec<String>)| format!("{key} [{}]", items.iter().map(|item| quote(item)).collect::<Vec<_>>().join(", "));
        values.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    fn name(&self) -> &'static str {
        "TOON"
    }
}

/// One key's values. Only the last key's calls may hold a line that looks like a key: what stands
/// before the next key is all an earlier one can be.
fn value_of(words: &str, key: &str, next: Option<&String>) -> Result<Vec<String>, Error> {
    let at = opening(words, key).ok_or_else(|| Error::Parse(format!("missing key: {key} []")))?;
    let end = next.and_then(|next| opening(&words[at..], next)).map(|after| line_start(words, at + after));
    let own = &words[..end.unwrap_or(words.len())];
    // Words with a quote or a bracket of their own never close: they are one value, when they end as
    // a value does. Of the last key only a reply is words; any other call is to be written again.
    let whole = || own[at..].trim_end().strip_suffix(']').filter(|value| end.is_some() || value.starts_with("reply(") && value.ends_with(')'));
    split_list(own, at).or_else(|problem| whole().map(|value| vec![value.trim().to_string()]).ok_or(problem))
}

/// Where the line that holds `at` begins.
fn line_start(words: &str, at: usize) -> usize {
    words[..at].rfind('\n').map_or(0, |end| end + 1)
}

/// Just after the `[` of the first line that starts with the key: `  act [` → the place after `[`.
fn opening(words: &str, key: &str) -> Option<usize> {
    let mut start = 0;
    for line in words.split_inclusive('\n') {
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        if let Some(rest) = line[indent..].strip_prefix(key) {
            let gap = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            if rest[gap..].starts_with('[') {
                return Some(start + indent + key.len() + gap + 1);
            }
        }
        start += line.len();
    }
    None
}

/// The values from `at`, just after a `[`, to its `]`.
pub fn split_list(text: &str, at: usize) -> Result<Vec<String>, Error> {
    let (mut items, mut start, mut here, mut depth) = (Vec::new(), at, at, 0i32);
    // A block is one only where a part begins, or its value after `text:`; `cat <<< words` is a command.
    let mut begins = true;
    while let Some(ch) = text[here..].chars().next() {
        if begins && let Some(block) = block::read(&text[here..])? {
            here += block.length;
            begins = false;
            continue;
        }
        match ch {
            '"' => {
                here = after_quoted(text, here).ok_or_else(unclosed)?;
                begins = false;
                continue;
            }
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && begins_call_below(&text[here + 1..]) {
                    items.push(&text[start..=here]);
                    start = here + 1;
                }
            }
            ',' if depth == 0 => {
                items.push(&text[start..here]);
                start = here + 1;
            }
            ']' if depth == 0 || is_all_after_a_block(text, here) => {
                // The last call may have a `)` too few after its block.
                let last = format!("{}{}", &text[start..here], ")".repeat(depth.max(0) as usize));
                return Ok(items.into_iter().chain([last.as_str()]).filter(|item| !item.trim().is_empty()).map(unquote).collect());
            }
            _ => {}
        }
        begins = matches!(ch, '(' | ',' | ':' | '=') || begins && ch.is_whitespace();
        here += ch.len_utf8();
    }
    // Every call is closed, and only the `]` after the last was left out.
    if depth == 0 && text.trim_end().ends_with(')') {
        return Ok(items.into_iter().chain([&text[start..]]).filter(|item| !item.trim().is_empty()).map(unquote).collect());
    }
    Err(unclosed())
}

/// Whether another call begins on a line below, with no comma before it: a model may leave it out.
fn begins_call_below(rest: &str) -> bool {
    let next = rest.trim_start();
    let name = next.len() - next.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '.').len();
    rest[..rest.len() - next.len()].contains('\n') && name > 0 && next[name..].starts_with('(')
}

/// Whether the `]` at `at` ends the text, with nothing but brackets between it and a block.
fn is_all_after_a_block(text: &str, at: usize) -> bool {
    text[at + 1..].trim().is_empty() && text[..at].trim_end_matches(|c: char| c == ')' || c.is_whitespace()).ends_with(">>>")
}

fn unclosed() -> Error {
    Error::Parse(format!("a quote, a ( or a [ is never closed. {}", block::HOW))
}

/// The place after the text in quotes that begins at `at`. A `\"` in it does not end it.
pub fn after_quoted(text: &str, at: usize) -> Option<usize> {
    let mut escaped = false;
    for (n, ch) in text[at..].char_indices().skip(1) {
        match ch {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(at + n + 1),
            _ => {}
        }
    }
    None
}

/// `"17, then 16"` → `17, then 16`, and `"say \"hi\""` → `say "hi"`. A value with plain quotes only
/// inside it is kept as it is.
pub fn unquote(value: &str) -> String {
    let value = value.trim();
    let Some(inside) = value.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) else { return value.to_string() };
    if !inside.contains('"') {
        return inside.to_string();
    }
    // Only `\"` shows that a model wrote its text as JSON does; a lone `\n` may be the text's own.
    let is_json = inside.contains("\\\"");
    is_json.then(|| serde_json::from_str(value).ok()).flatten().unwrap_or_else(|| value.to_string())
}

/// Quotes around a value only when it would not read back as one value without them.
pub fn quote(value: &str) -> String {
    let reads_back = |written: &String| split_list(&format!("{written}]"), 0).is_ok_and(|items| items == [value]);
    let as_it_is = value.to_string();
    let quoted = format!("\"{value}\"");
    [as_it_is, quoted].into_iter().find(reads_back).unwrap_or_else(|| serde_json::Value::from(value).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acts(words: &str) -> Vec<String> {
        let keys = ["think".to_string(), "act".to_string()];
        let values = Toon.parse(&keys, words).unwrap();
        // What the history keeps is read as the same calls again.
        assert_eq!(Toon.parse(&keys, &Toon.write(&values)).unwrap(), values);
        values[1].1.clone()
    }

    const PROGRAM: &str = "def main():\n    print(\"one, (two\", 'it]')\nact [reply(no)]\nx = \"\"\"";

    #[test]
    fn a_program_in_a_block_is_read_as_it_is_and_the_calls_after_it_too() {
        let write = format!("files.write(app.py, <<<\n{PROGRAM}\n>>>)");
        assert_eq!(acts(&format!("think [write it]\nact [{write}, terminal.run(python3 app.py)]")), [write, "terminal.run(python3 app.py)".to_string()]);
    }

    #[test]
    fn a_bracket_too_few_after_the_last_call_is_put_there() {
        assert_eq!(acts("think [x]\nact [skills.open(a), files.write(b.py, <<<\nadd (one\n>>>)\n"), ["skills.open(a)", "files.write(b.py, <<<\nadd (one\n>>>)"]);
        assert_eq!(acts("think [x]\nact [skills.open(a), plan(add(check, <<<\nadd (one\n>>>)]\n"), ["skills.open(a)", "plan(add(check, <<<\nadd (one\n>>>))"]);
    }

    #[test]
    fn json_arguments_with_quotes_in_their_text_are_one_call() {
        let call = r#"files.write({"path": "a.py", "text": "print(\"(\")\n"})"#;
        assert_eq!(acts(&format!("think [x]\nact [{call}, reply(ok)]")), [call, "reply(ok)"]);
        assert_eq!(acts(r#"think [x]
act ["terminal.run(echo \"a, b\")"]"#), [r#"terminal.run(echo "a, b")"#]);
    }

    #[test]
    fn a_thought_with_a_bracket_or_quote_of_its_own_does_not_spoil_the_calls() {
        for thought in ["1) look first", "it's 3\" wide", "a (b"] {
            assert_eq!(acts(&format!("think [{thought}]\nact [files.open(a.py)]")), ["files.open(a.py)"]);
        }
    }

    #[test]
    fn a_call_that_never_closes_is_told_how_a_block_is_written() {
        let keys = ["act".to_string()];
        for words in ["act [terminal.run(echo \"hi)]", "act [files.write(a.py, <<<\nx = 1\n)]"] {
            let problem = Toon.parse(&keys, words).unwrap_err().to_string();
            assert!(problem.contains("never closed") && problem.contains(">>>"), "{problem}");
        }
    }
}
