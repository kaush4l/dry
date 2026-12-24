//! The round trip with the real files: Kokoro says a sentence, Whisper hears it back. The files are not in the
//! repository (and too large for it), so this runs only when asked: `cargo test -- --include-ignored`.

use std::{env, fs};

use models::kokoro::{Kokoro, RATE, Voice};
use models::phonemes::{English, spanish};
use models::whisper::Whisper;
use models::{mel, score, sound};

fn kept(name: &str) -> Vec<u8> {
    let folder = env::var_os("DRY_MODELS").map(Into::into).unwrap_or_else(|| env::home_dir().unwrap().join("Library/Caches/dry-models"));
    fs::read(folder.join(name)).unwrap_or_else(|why| panic!("{name}: {why}"))
}

#[test]
#[ignore = "needs the models' files in ~/Library/Caches/dry-models"]
fn what_kokoro_says_whisper_hears() {
    let whisper = Whisper::load(kept("whisper-base/encoder.onnx"), kept("whisper-base/decoder.onnx"), &kept("whisper-base/vocab.json")).unwrap();
    let kokoro = Kokoro::load(kept("kokoro/kokoro.onnx")).unwrap();
    let english = English::load(&String::from_utf8(kept("kokoro/us_gold.json")).unwrap()).unwrap();
    let texts = [
        ("en", "kokoro/af_heart.bin", "The meeting moved to Thursday, so you have the afternoon free."),
        ("es", "kokoro/ef_dora.bin", "La reunión se cambió al jueves, así que tienes la tarde libre."),
    ];
    for (language, voice, text) in texts {
        let signs = if language == "es" { spanish(text) } else { english.signs(text).signs };
        let said = kokoro.say(&signs, &Voice::read(&kept(voice)).unwrap(), 1).unwrap();
        let heard = whisper.words(&whisper.look(&sound::resample(&said, RATE, mel::RATE)).unwrap(), language).unwrap().words;
        assert_eq!(score::wrong(text, &heard), 0, "{heard}");
    }
}
