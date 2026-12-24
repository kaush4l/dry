//! Text as words: where each is, and how it reads with case and punctuation aside. What a recogniser
//! writes is loose in both, so whatever compares it compares these.

use std::ops::Range;

/// One word: its place in the text, and itself in small letters.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub at: Range<usize>,
    pub word: String,
}

/// The words of `text`. An apostrophe inside one belongs to it (`it's`); a letter of a script written
/// without spaces is a word by itself.
pub fn tokens(text: &str) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut is_open = false;
    let mut letters = text.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let next_is_letter = letters.peek().is_some_and(|(_, next)| next.is_alphanumeric());
        let is_inside = letter.is_alphanumeric() || (is_open && next_is_letter && matches!(letter, '\'' | '’'));
        if !is_inside {
            is_open = false;
            continue;
        }
        let end = at + letter.len_utf8();
        let alone = is_unspaced(letter);
        match tokens.last_mut().filter(|_| is_open && !alone) {
            Some(token) => {
                token.at.end = end;
                token.word.extend(letter.to_lowercase());
            }
            None => tokens.push(Token { at: at..end, word: letter.to_lowercase().collect() }),
        }
        is_open = !alone;
    }
    tokens
}

/// What follows the first `count` words of `text`, without the punctuation between.
pub fn after(text: &str, count: usize) -> &str {
    if count == 0 {
        return text.trim();
    }
    tokens(text).get(count).map_or("", |token| text[token.at.start..].trim_end())
}

/// Whether what ends with `before` needs a space before what begins with `after`.
pub fn needs_space(before: &str, after: &str) -> bool {
    let (Some(before), Some(after)) = (before.chars().next_back(), after.chars().next()) else { return false };
    !before.is_whitespace() && !after.is_whitespace() && !matches!(after, ',' | '.' | '?' | '!' | ';' | ':' | ')' | '…') && !matches!(before, '(' | '¿' | '¡') && !is_unspaced(before) && !is_unspaced(after)
}

/// The two, one after the other, with a space where one belongs.
pub fn joined(before: &str, after: &str) -> String {
    let space = if needs_space(before, after) { " " } else { "" };
    format!("{before}{space}{after}")
}

/// Whether a sentence ends here.
pub fn ends_a_sentence(text: &str) -> bool {
    text.trim_end_matches(['"', '”', '»', ')', '\'']).ends_with(['.', '?', '!', '…', '。', '？', '！'])
}

/// A letter of Chinese or Japanese, or its punctuation: written with no spaces between words.
fn is_unspaced(letter: char) -> bool {
    matches!(letter, '\u{3000}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FFEF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        tokens(text).into_iter().map(|token| token.word).collect()
    }

    #[test]
    fn words_are_found_with_case_and_punctuation_aside() {
        assert_eq!(words("Hey, Dry! It's 3.5 km."), ["hey", "dry", "it's", "3", "5", "km"]);
        assert_eq!(words("'quoted' words’"), ["quoted", "words"]);
        assert_eq!(words("¿Qué tal, Ñu?"), ["qué", "tal", "ñu"]);
        assert_eq!(words("小干开灯"), ["小", "干", "开", "灯"]);
        assert_eq!(words(" … "), [""; 0]);
    }

    #[test]
    fn what_follows_some_words_has_no_punctuation_before_it() {
        assert_eq!(after("Hey, Dry: open it.", 2), "open it.");
        assert_eq!(after("one two", 2), "");
        assert_eq!(after(" one two ", 0), "one two");
    }

    #[test]
    fn phrases_are_joined_with_a_space_only_where_one_belongs() {
        assert_eq!(joined("One.", "Two"), "One. Two");
        assert_eq!(joined("one", ", two"), "one, two");
        assert_eq!(joined("one ", "two"), "one two");
        assert_eq!(joined("", "one"), "one");
        assert_eq!(joined("你好。", "明天"), "你好。明天");
    }
}
