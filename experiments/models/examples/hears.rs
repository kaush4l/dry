//! Hearing only, to be weighed. See the README, "What it weighs".
use models::{Error, mel, sound, whisper::Whisper};

fn main() -> Result<(), Error> {
    let file = |n| std::fs::read(std::env::args().nth(n).unwrap_or_default());
    let whisper = Whisper::load(file(1)?, file(2)?, &file(3)?)?;
    let (samples, rate) = sound::read(&file(4)?)?;
    println!("{}", whisper.words(&whisper.look(&sound::resample(&samples, rate, mel::RATE))?, "en")?.words);
    Ok(())
}
