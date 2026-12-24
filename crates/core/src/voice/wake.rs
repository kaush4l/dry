//! The wake word, found in loosely recognised text: "Hey, dry.", "hey dry" and "Heydry" are it,
//! "they dry" and "hey drying" are not. What is said in the same breath after it is the command.

use super::word_list::{Token, tokens};

/// The fewest letters a wake word has: a shorter one would be heard in anything.
const LEAST_LETTERS: usize = 4;

/// The wake word as it is kept, or why it is none.
pub fn checked(words: &str) -> Result<String, String> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let letters: usize = tokens(&words).iter().map(|token| token.word.chars().count()).sum();
    if letters < LEAST_LETTERS {
        return Err(format!("{words}: a wake word has {LEAST_LETTERS} letters or more, so that it is not heard in other words"));
    }
    Ok(words)
}

/// How many words of `text` are gone once the wake word was said, itself included. None: it was not
/// said. One said again at once ("hey dry, hey dry, stop") counts as said once.
pub fn end(text: &str, wake: &str) -> Option<usize> {
    let wake: String = tokens(wake).into_iter().map(|token| token.word).collect();
    let words = tokens(text);
    let mut end = (0..words.len()).find_map(|start| said_at(&words, start, &wake))?;
    while let Some(again) = said_at(&words, end, &wake) {
        end = again;
    }
    Some(end)
}

/// Where the wake word ends when it begins at the word `start`: it is compared whole words at a time,
/// with the spaces between them aside.
fn said_at(words: &[Token], start: usize, wake: &str) -> Option<usize> {
    let mut left = wake;
    for (at, token) in words.iter().enumerate().skip(start) {
        left = left.strip_prefix(token.word.as_str())?;
        if left.is_empty() {
            return Some(at + 1);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::word_list::after;

    fn command<'a>(text: &'a str, wake: &str) -> Option<&'a str> {
        end(text, wake).map(|count| after(text, count))
    }

    #[test]
    fn it_is_found_however_the_recogniser_writes_it() {
        for text in ["hey dry open it", "Hey, Dry, open it", "Hey dry. open it", "HEY DRY! open it", "heydry open it", "so, um, hey, Dry: open it"] {
            assert_eq!(command(text, "hey dry"), Some("open it"), "{text}");
        }
        assert_eq!(command("Oye, Seco: abre", "oye seco"), Some("abre"));
        assert_eq!(command("小干开灯", "小干"), Some("开灯"));
    }

    #[test]
    fn it_is_not_found_inside_other_words() {
        for text in ["they dry it", "hey drying it", "hey there dry", "hey", "dry", "whey dry", "hey dry's", ""] {
            assert_eq!(command(text, "hey dry"), None, "{text}");
        }
    }

    #[test]
    fn words_said_in_the_same_breath_belong_to_the_command() {
        assert_eq!(command("Hey dry", "hey dry"), Some(""));
        assert_eq!(command("Hey dry, what's the time?", "hey dry"), Some("what's the time?"));
        assert_eq!(command("hey dry, hey dry, stop", "hey dry"), Some("stop"));
    }

    #[test]
    fn a_wake_word_too_short_to_be_told_apart_is_refused() {
        assert_eq!(checked("  Hey   dry "), Ok("Hey dry".into()));
        assert!(checked("hi!").unwrap_err().contains("4 letters"));
        assert!(checked("").is_err());
    }
}
