//! score.rs: how many words were heard wrong. Capitals and punctuation do not count; accents do.

/// The words of a text, as they are compared.
pub fn words(text: &str) -> Vec<String> {
    let kept = |c: char| c.is_alphanumeric() || c == '\'';
    text.to_lowercase().replace('’', "'").split(|c| !kept(c)).filter(|word| !word.is_empty()).map(String::from).collect()
}

/// The fewest words to change, add or remove to get from what was said to what was heard.
pub fn wrong(said: &str, heard: &str) -> usize {
    let (said, heard) = (words(said), words(heard));
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for (i, a) in said.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, b) in heard.iter().enumerate() {
            let best = (corner + usize::from(a != b)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], best);
        }
    }
    row[heard.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_changed_missing_and_added_words() {
        assert_eq!(wrong("Open the kitchen window.", "open the kitchen window"), 0);
        assert_eq!(wrong("open the kitchen window", "open a kitchen window"), 1);
        assert_eq!(wrong("open the kitchen window", "the kitchen window please now"), 3);
        assert_eq!(wrong("one two", ""), 2);
        assert_eq!(wrong("¿Qué hora es?", "que hora es"), 1);
    }
}
