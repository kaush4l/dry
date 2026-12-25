//! The round trip with the real files: Kokoro says a sentence, at several speeds, and Whisper hears it
//! back. The files are not in the repository (and too large for it), so this runs only when asked:
//! `cargo test -p dry-speech -- --include-ignored`, with them in `DRY_MODELS` or `~/Library/Caches/dry-models`.

use std::path::PathBuf;

use dry_core::voice::{Hear, Part, Say, Sound, Speak, Worker};
use dry_speech::load;

fn part(part: &str, name: &str, language: &str, path: &str) -> Part {
    let folder = std::env::var_os("DRY_MODELS").map(PathBuf::from).unwrap_or_else(|| std::env::home_dir().unwrap().join("Library/Caches/dry-models"));
    Part { part: part.into(), name: name.into(), language: language.into(), path: folder.join(path) }
}

fn both() -> (Box<dyn Hear>, Box<dyn Speak>) {
    let whisper = [part("encoder", "", "", "whisper-base/encoder.onnx"), part("decoder", "", "", "whisper-base/decoder.onnx"), part("words", "", "", "whisper-base/vocab.json")];
    let kokoro = [part("voice-maker", "", "", "kokoro/kokoro.onnx"), part("voice", "Heart", "en-US", "kokoro/af_heart.bin"), part("voice", "Dora", "es-ES", "kokoro/ef_dora.bin"), part("phonemes", "", "en", "kokoro/us_gold.json")];
    match (load("whisper", &whisper).unwrap(), load("kokoro", &kokoro).unwrap()) {
        (Worker::Hears(hears), Worker::Speaks(speaks)) => (hears, speaks),
        _ => panic!("the one hears and the other speaks"),
    }
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(String::from).collect()
}

/// All the sound of it.
fn said(speaks: &mut Box<dyn Speak>, what: &Say) -> Sound {
    let mut all = Sound::default();
    speaks.say(what, &mut |sound| { all.rate = sound.rate; all.samples.extend(sound.samples); true }).unwrap();
    all
}

#[test]
#[ignore = "needs the models' files in ~/Library/Caches/dry-models"]
fn what_one_says_the_other_hears_at_every_speed() {
    let (mut whisper, mut kokoro) = both();
    let texts = [("en-US", "The meeting moved to Thursday, so you have the afternoon free."), ("es-MX", "La reunión se cambió al jueves, así que tienes la tarde libre.")];
    for (language, text) in texts {
        let mut lasted = f32::MAX;
        for speed in [0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.] {
            let said: Sound = said(&mut kokoro, &Say { words: text.into(), language: language.into(), voice: None, speed, options: Vec::new() });
            let heard = whisper.hear(&said, language).unwrap();
            println!("{speed}: {:.2} s: {heard}", said.lasts());
            assert!(said.lasts() < lasted, "faster is shorter");
            lasted = said.lasts();
            // (Said much faster, it loses up to three, more in Spanish.)
            let lost = words(text).iter().filter(|word| !words(&heard).contains(word)).count();
            assert!(lost <= if speed > 1.5 { 3 } else { 0 }, "at {speed}: {heard}");
        }
    }
    let time = said(&mut kokoro, &Say { words: "The train leaves at 5:30.".into(), language: "en-US".into(), voice: Some("Heart".into()), speed: 1., options: Vec::new() });
    let heard = whisper.hear(&time, "en-US").unwrap();
    assert!((heard.contains("5:30") || heard.contains("5.30")) || heard.contains("530") || heard.to_lowercase().contains("five thirty"), "{heard}");
}
