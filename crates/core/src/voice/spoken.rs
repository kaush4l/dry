//! What of a reply is said aloud: its words, a sentence at a time, without code, addresses or marks.
//! By sentence, because some browsers stop in the middle of a long text, and because the person can
//! change the voice or the speed while it speaks.

use crate::ui::reply::Reply;

/// A sentence longer than this is said in parts, cut at a comma or a space, in bytes.
const LONGEST: usize = 240;

/// The sentences of a reply, in order.
pub fn sentences(reply: &str) -> Vec<String> {
    // One that cannot be read as the app's elements is words all the same.
    let words = Reply::read(reply).map_or_else(|_| reply.to_string(), |reply| reply.spoken());
    let sentences = paragraphs(&words).into_iter().flat_map(|paragraph| split(&plain(&paragraph)));
    sentences.flat_map(shortened).filter(|sentence| sentence.chars().any(char::is_alphanumeric)).collect()
}

/// The paragraphs, list items and headings, each one text; without the blocks of code.
fn paragraphs(words: &str) -> Vec<String> {
    let mut paragraphs = vec![String::new()];
    let mut fence: Option<&str> = None;
    for line in words.lines() {
        let trimmed = line.trim();
        let mark = ["```", "~~~"].into_iter().find(|mark| trimmed.starts_with(mark));
        match (fence, mark) {
            (Some(open), Some(mark)) if open == mark => fence = None,
            (Some(_), _) => {}
            (None, Some(mark)) => {
                fence = Some(mark);
                paragraphs.push(String::new());
            }
            (None, None) => add_line(&mut paragraphs, line, trimmed),
        }
    }
    paragraphs
}

fn add_line(paragraphs: &mut Vec<String>, line: &str, trimmed: &str) {
    let is_code = line.starts_with("    ") && !starts_an_item(trimmed) && paragraphs.last().is_some_and(String::is_empty);
    let is_rule = !trimmed.chars().any(char::is_alphanumeric);
    if is_code || is_rule {
        paragraphs.push(String::new());
        return;
    }
    if starts_an_item(trimmed) || trimmed.starts_with(['#', '|', '>']) {
        paragraphs.push(String::new());
    }
    if let Some(last) = paragraphs.last_mut() {
        if !last.is_empty() {
            last.push(' ');
        }
        last.push_str(&without_its_mark(trimmed));
    }
    // A heading and a row of a table are whole.
    if trimmed.starts_with(['#', '|']) {
        paragraphs.push(String::new());
    }
}

fn starts_an_item(line: &str) -> bool {
    let after_number = line.trim_start_matches(|letter: char| letter.is_ascii_digit());
    let is_numbered = after_number.len() < line.len() && [". ", ") "].iter().any(|mark| after_number.starts_with(mark));
    is_numbered || ["- ", "* ", "+ "].iter().any(|mark| line.starts_with(mark))
}

/// The line without what says that it is a heading, an item, a quote or a table's row.
fn without_its_mark(line: &str) -> String {
    if line.starts_with('|') {
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).filter(|cell| !cell.is_empty()).collect();
        return cells.join(", ");
    }
    let line = line.trim_start_matches(['#', '>', ' ']);
    let line = ["- ", "* ", "+ "].iter().find_map(|mark| line.strip_prefix(mark)).unwrap_or(line);
    line.trim_start_matches("[ ] ").trim_start_matches("[x] ").to_string()
}

/// Without the marks of Markdown: a link is its words, a picture and an address are nothing, and a
/// name in back quotes is itself.
fn plain(words: &str) -> String {
    let words = without_links(words);
    let words: Vec<&str> = words.split_whitespace().filter(|word| !word.contains("://")).collect();
    let words = words.join(" ").replace("**", "").replace("__", "").replace("~~", "").replace('`', "");
    words.split(' ').map(unmarked).collect::<Vec<_>>().join(" ")
}

/// `*word*.` is `word.`: one star or line is a mark only at the edge of a word, so `2 * 3` and
/// `file_name` stay.
fn unmarked(word: &str) -> String {
    let word = word.strip_prefix(['*', '_']).filter(|rest| !rest.is_empty()).unwrap_or(word);
    let end = word.trim_end_matches(|letter: char| letter.is_ascii_punctuation() && !matches!(letter, '*' | '_')).len();
    match word[..end].strip_suffix(['*', '_']) {
        Some(inside) if !inside.is_empty() => format!("{inside}{}", &word[end..]),
        _ => word.to_string(),
    }
}

fn without_links(words: &str) -> String {
    let mut plain = String::new();
    let mut rest = words;
    while let Some(link) = next_link(rest) {
        plain.push_str(&rest[..link.start]);
        plain.push_str(link.words);
        rest = &rest[link.end..];
    }
    plain + rest
}

struct Link<'a> {
    start: usize,
    end: usize,
    /// None of a picture's.
    words: &'a str,
}

/// The first `[words](address)` or `![about](address)`.
fn next_link(text: &str) -> Option<Link<'_>> {
    let middle = text.find("](")?;
    let Some(open) = text[..middle].rfind('[') else {
        // No link began before this one: look after it.
        let after = middle + 2;
        return next_link(&text[after..]).map(|link| Link { start: link.start + after, end: link.end + after, words: link.words });
    };
    let end = middle + text[middle..].find(')')? + 1;
    let is_picture = text[..open].ends_with('!');
    Some(match is_picture {
        true => Link { start: open - 1, end, words: "" },
        false => Link { start: open, end, words: &text[open + 1..middle] },
    })
}

/// The sentences of one paragraph: each ends at its mark, when a space and something new follow.
fn split(words: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut start = 0;
    let letters: Vec<(usize, char)> = words.char_indices().collect();
    for (index, &(at, letter)) in letters.iter().enumerate() {
        let next = |ahead: usize| letters.get(index + ahead).map(|(_, next)| *next);
        let is_wide = matches!(letter, '。' | '？' | '！');
        let is_end = matches!(letter, '.' | '?' | '!' | '…') && next(1).is_some_and(char::is_whitespace);
        // (`1.` before an item is its number, not a sentence.)
        let is_number = words[start..at].trim().chars().all(|letter| letter.is_ascii_digit());
        if is_wide || (is_end && !is_number && !next(2).is_some_and(char::is_lowercase)) {
            let end = at + letter.len_utf8();
            sentences.push(words[start..end].trim().to_string());
            start = end;
        }
    }
    sentences.push(words[start..].trim().to_string());
    sentences
}

/// The sentence, in parts when it is long.
fn shortened(sentence: String) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = sentence.as_str();
    while rest.len() > LONGEST {
        let most = (0..=LONGEST).rev().find(|&at| rest.is_char_boundary(at)).unwrap_or(0);
        let mark = rest[..most].char_indices().rev().find(|(_, letter)| matches!(letter, ',' | ';' | ':' | '，' | '、'));
        let cut = mark.map(|(at, letter)| at + letter.len_utf8()).or_else(|| rest[..most].rfind(' '));
        let (part, left) = rest.split_at(cut.filter(|&cut| cut > 0).unwrap_or(most));
        parts.push(part.trim().to_string());
        rest = left.trim_start();
    }
    parts.push(rest.to_string());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_said_by_sentence_and_its_code_is_not() {
        let reply = "It works now. Run `main.py` with this:\n\n```python\nprint('secret')\n```\n\nThen look at 3.5 of them, e.g. the first! Is it right?";
        assert_eq!(sentences(reply), ["It works now.", "Run main.py with this:", "Then look at 3.5 of them, e.g. the first!", "Is it right?"]);
        assert_eq!(sentences("Before.\n~~~\n```\ncode\n~~~\nAfter."), ["Before.", "After."]);
        assert_eq!(sentences("One.\n```\nnever closed"), ["One."]);
        assert_eq!(sentences("One:\n\n    let code = 1;\n\nTwo."), ["One:", "Two."]);
    }

    #[test]
    fn marks_and_addresses_are_not_said() {
        let reply = "# The **plan**\n- [x] *Read* [the book](https://a.b/c) at https://d.e now\n- ![a cat](cat.png) Done\n1. First\n\n---\n> A quote, 2 * 3 and file_name.";
        assert_eq!(sentences(reply), ["The plan", "Read the book at now", "Done", "1. First", "A quote, 2 * 3 and file_name."]);
        assert_eq!(sentences("| Way | Time |\n|---|---|\n| Drip | 5 min |"), ["Way, Time", "Drip, 5 min"]);
        assert_eq!(sentences("an ](odd) [one and [two](x) end"), ["an ](odd) [one and two end"]);
    }

    #[test]
    fn of_a_reply_with_elements_its_words_and_labels_are_said() {
        let reply = "Pick one.\n- label: The first is cheaper.\n- button: Take it\n  - say: Take it\nOr ask.";
        assert_eq!(sentences(reply), ["Pick one.", "The first is cheaper.", "Or ask."]);
    }

    #[test]
    fn a_long_sentence_is_said_in_parts_that_lose_nothing() {
        let long = "word, ".repeat(100) + "end";
        let parts = sentences(&long);
        assert!(parts.iter().all(|part| part.len() <= LONGEST) && parts.len() > 2);
        assert_eq!(parts.join(" "), long);
        let unbroken = "ñ".repeat(400);
        assert_eq!(sentences(&unbroken).concat(), unbroken);
    }

    #[test]
    fn a_reply_with_nothing_to_say_says_nothing() {
        for reply in ["", "---", "```\ncode\n```", "…"] {
            assert_eq!(sentences(reply), [""; 0], "{reply}");
        }
        assert_eq!(sentences("你好。明天见！"), ["你好。", "明天见！"]);
    }
}
