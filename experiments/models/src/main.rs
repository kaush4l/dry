//! The experiment as a program. One run does one thing, so that `/usr/bin/time -l` can say what it needed.
//!
//!   models look <model.onnx>                        what goes in and out of a graph
//!   models hear <language> <file.wav>...            what Whisper hears, one line for each file
//!   models say <en|es> <sentences.txt> <folder>     Kokoro says each line, into wav files
//!   models signs <en|es> <sentences.txt>            the signs only
//!   models score <said.txt> <heard.txt>             words heard wrong, line by line
//!
//! The files are read from ~/Library/Caches/dry-models, or from the folder in DRY_MODELS.

use std::path::{Path, PathBuf};
use std::time::Instant;
use std::{env, fs};

use models::kokoro::{Kokoro, Voice};
use models::phonemes::{English, spanish};
use models::whisper::Whisper;
use models::{Error, kokoro, mel, score, sound};

fn main() -> Result<(), Error> {
    let words: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["look", file] => look(file),
        ["hear", language, ref files @ ..] if !files.is_empty() => hear(language, files),
        ["say", language, text, folder] => say(language, text, Path::new(folder)),
        ["signs", language, text] => {
            let signs_of = signs_of(language)?;
            lines(text)?.iter().for_each(|line| println!("{}", signs_of(line)));
            Ok(())
        }
        ["score", said, heard] => count(said, heard),
        _ => Err("models look | hear | say | signs | score; the top of src/main.rs says how".into()),
    }
}

fn kept(name: &str) -> Result<Vec<u8>, Error> {
    let folder = env::var_os("DRY_MODELS").map(PathBuf::from).or_else(|| Some(env::home_dir()?.join("Library/Caches/dry-models"))).ok_or("no home folder")?;
    fs::read(folder.join(name)).map_err(|why| format!("{name}: {why}").into())
}

fn lines(file: &str) -> Result<Vec<String>, Error> {
    Ok(fs::read_to_string(file)?.lines().filter(|line| !line.trim().is_empty()).map(String::from).collect())
}

fn look(file: &str) -> Result<(), Error> {
    let model = rten::Model::load_file(file)?;
    for (what, ids) in [("in ", model.input_ids()), ("out", model.output_ids())] {
        for info in ids.iter().filter_map(|&id| model.node_info(id)) {
            println!("{what} {} {:?} {:?}", info.name().unwrap_or("?"), info.dtype(), info.shape());
        }
    }
    Ok(())
}

fn hear(language: &str, files: &[&str]) -> Result<(), Error> {
    let start = Instant::now();
    let whisper = Whisper::load(kept("whisper-base/encoder.onnx")?, kept("whisper-base/decoder.onnx")?, &kept("whisper-base/vocab.json")?)?;
    eprintln!("loaded in {:.2} s", start.elapsed().as_secs_f32());
    for file in files {
        let (samples, rate) = sound::read(&fs::read(file)?)?;
        let samples = sound::resample(&samples, rate, mel::RATE);
        let start = Instant::now();
        mel::picture(&samples);
        let picture = start.elapsed();
        let start = Instant::now();
        let seen = whisper.look(&samples)?;
        let looked = start.elapsed();
        let heard = whisper.words(&seen, language)?;
        let all = start.elapsed();
        println!("{}", heard.words);
        eprintln!(
            "{file}: {:.1} s of sound; picture {:.0} ms, encoder {:.0} ms, {} pieces of {:.1} ms; words after {:.2} s",
            samples.len() as f32 / mel::RATE as f32,
            picture.as_secs_f32() * 1e3,
            (looked - picture).as_secs_f32() * 1e3,
            heard.pieces,
            (all - looked).as_secs_f32() * 1e3 / heard.pieces.max(1) as f32,
            all.as_secs_f32()
        );
    }
    Ok(())
}

type Signs = Box<dyn Fn(&str) -> String>;

/// What turns a sentence of this language into signs.
fn signs_of(language: &str) -> Result<Signs, Error> {
    match language {
        "en" => {
            let english = English::load(std::str::from_utf8(&kept("kokoro/us_gold.json")?)?)?;
            Ok(Box::new(move |line| {
                let spelled = english.signs(line);
                if !spelled.guessed.is_empty() {
                    eprintln!("not in the dictionary, so guessed: {}", spelled.guessed.join(", "));
                }
                spelled.signs
            }))
        }
        "es" => Ok(Box::new(spanish)),
        other => Err(format!("no signs for {other} here").into()),
    }
}

fn say(language: &str, text: &str, folder: &Path) -> Result<(), Error> {
    fs::create_dir_all(folder)?;
    let start = Instant::now();
    let signs_of = signs_of(language)?;
    eprintln!("words to signs, loaded in {:.2} s", start.elapsed().as_secs_f32());
    let start = Instant::now();
    let kokoro = Kokoro::load(kept("kokoro/kokoro.onnx")?)?;
    let voice = Voice::read(&kept(if language == "es" { "kokoro/ef_dora.bin" } else { "kokoro/af_heart.bin" })?)?;
    eprintln!("Kokoro loaded in {:.2} s", start.elapsed().as_secs_f32());
    for (n, line) in lines(text)?.iter().enumerate() {
        let start = Instant::now();
        let signs = signs_of(line);
        let samples = kokoro.say(&signs, &voice, 1)?;
        let took = start.elapsed().as_secs_f32();
        let long = samples.len() as f32 / kokoro::RATE as f32;
        let file = folder.join(format!("{language}-{:02}.wav", n + 1));
        fs::write(&file, sound::write(&samples, kokoro::RATE))?;
        eprintln!("{}: {long:.2} s of sound in {took:.2} s, {:.1} times as fast as speech; {signs}", file.display(), long / took);
    }
    Ok(())
}

fn count(said: &str, heard: &str) -> Result<(), Error> {
    let (said, heard) = (lines(said)?, fs::read_to_string(heard)?.lines().map(String::from).collect::<Vec<_>>());
    if said.len() != heard.len() {
        return Err(format!("{} lines were said and {} heard", said.len(), heard.len()).into());
    }
    let (mut all, mut wrong) = (0, 0);
    for (said, heard) in said.iter().zip(&heard) {
        let errors = score::wrong(said, heard);
        (all, wrong) = (all + score::words(said).len(), wrong + errors);
        if errors > 0 {
            println!("{errors} wrong\n  said  {said}\n  heard {heard}");
        }
    }
    println!("{wrong} of {all} words wrong ({:.1} in 100)", wrong as f32 * 100.0 / all as f32);
    Ok(())
}
