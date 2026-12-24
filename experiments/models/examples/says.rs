//! Speaking only, to be weighed. See the README, "What it weighs".
use models::kokoro::{Kokoro, RATE, Voice};
use models::phonemes::{English, spanish};
use models::{Error, sound};

fn main() -> Result<(), Error> {
    let file = |n| std::fs::read(std::env::args().nth(n).unwrap_or_default());
    let kokoro = Kokoro::load(file(1)?)?;
    let english = English::load(std::str::from_utf8(&file(3)?)?)?;
    let text = std::env::args().nth(4).unwrap_or_default();
    let signs = if text.contains('¿') { spanish(&text) } else { english.signs(&text).signs };
    std::fs::write("says.wav", sound::write(&kokoro.say(&signs, &Voice::read(&file(2)?)?, 1)?, RATE))?;
    Ok(())
}
