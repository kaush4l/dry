//! phonemes.rs: words to the signs Kokoro learned from. English: misaki's gold dictionary, joined as misaki does,
//! and a guess for a word it lacks. Spanish is read by rules alone.

use std::cell::RefCell;

use tinyg2p::Reader;
use uccharan::kokoro::{MisakiLexicon, espeak_style_to_misaki, phonemize};
use uccharan::profile::{Profile, unmapped};
use uccharan::{Lang, Options, Phonemizer};

use crate::Error;

pub struct English {
    dictionary: MisakiLexicon,
    guess: Reader,
}

pub struct Spelled {
    pub signs: String,
    /// The words no dictionary had, so how they sound is a guess.
    pub guessed: Vec<String>,
}

impl English {
    /// `gold` is misaki's `us_gold.json`. Its silver one is left out: it was made with espeak-ng (docs/models.md, 2).
    pub fn load(gold: &str) -> Result<English, Error> {
        Ok(English { dictionary: MisakiLexicon::from_json(gold, "{}", false)?, guess: Reader::language("en-US")? })
    }

    pub fn signs(&self, text: &str) -> Spelled {
        let guessed = RefCell::new(Vec::new());
        let signs = phonemize(&self.dictionary, text, &|word| {
            guessed.borrow_mut().push(word.to_string());
            let read = self.guess.read(word, 1).ok()?;
            let ipa: String = read.iter().map(|part| part.reading.ipa()).collect::<Vec<_>>().join(" ");
            (!ipa.is_empty()).then(|| espeak_style_to_misaki(&stress_at_vowel(&ipa), false))
        });
        Spelled { signs: sayable(&signs), guessed: guessed.into_inner() }
    }
}

/// The guess marks where a loud syllable begins (ˈflɑm), Kokoro learned the mark right before its vowel (flˈɑm).
fn stress_at_vowel(ipa: &str) -> String {
    let (mut moved, mut mark) = (String::new(), None);
    for sign in ipa.chars() {
        if matches!(sign, 'ˈ' | 'ˌ') {
            mark = Some(sign);
        } else {
            if "aeiouæɑɐɒɔəɚɛɜɝɪʊʌ".contains(sign) {
                moved.extend(mark.take());
            }
            moved.push(sign);
        }
    }
    moved
}

pub fn spanish(text: &str) -> String {
    sayable(&Phonemizer::new().render(text, &Options::new(Lang::Es), Profile::Kokoro, true))
}

/// Kokoro's own signs only: it has no id for another.
fn sayable(signs: &str) -> String {
    let unknown = unmapped(signs, Profile::Kokoro);
    signs.chars().filter(|sign| !unknown.contains(sign)).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLD: &str = r#"{"the": "ði", "open": "ˈOpən", "window": "wˈɪndO", "read": {"DEFAULT": "ɹˈid", "VBD": "ɹˈɛd"}}"#;

    #[test]
    fn a_word_of_the_dictionary_is_read_as_it_says_and_another_is_guessed() {
        let english = English::load(GOLD).unwrap();
        let known = english.signs("Open the window.");
        assert_eq!(known.signs, "ˈOpən ðə wˈɪndO.");
        assert!(known.guessed.is_empty());
        let new = english.signs("Open the flombit.");
        assert_eq!(new.guessed, ["flombit"]);
        assert_eq!(new.signs, "ˈOpən ðə flˈɑmbət.");
    }

    #[test]
    fn spanish_is_read_by_rules_numbers_too() {
        assert_eq!(spanish("La ventana está abierta."), "la βentˈana estˈa aβjˈeɾta.");
        assert!(!spanish("Son las 25.").contains(|c: char| c.is_ascii_digit()));
    }
}
