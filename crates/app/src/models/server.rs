//! A server that hears or speaks: any that takes these two requests, which most do. What the person set of
//! it goes along as it is, each by its parameter's key, so a server with another parameter needs only a line
//! in its file.
//!
//! ```text
//!   api: transcriptions   POST <address>/audio/transcriptions   a form: file (wav), model, language, …   ──► {"text": "…"}
//!   api: speech           POST <address>/audio/speech           {"model", "input", "voice", "response_format": "wav", …} ──► a wav file
//! ```
//!
//! The key is read from the variable the file names, when it is asked, and goes to that address alone: no
//! redirect is followed.

use std::io::Read;

use dry_core::models::Model;
use dry_core::voice::sound::{read, resample, write};
use dry_core::voice::{Hear, Say, Sound, Speak, Why, Worker};
use serde_json::{Value, json};

use crate::serve::web_fetch::agent;

/// The most an answer may weigh: ten minutes of sound.
const MOST: u64 = 60_000_000;
/// How many samples a second the sound sent has: what listening models are made for.
const RATE: usize = 16_000;
/// What parts a form; it is in no wav file by chance, and in no parameter (each is one line).
const BETWEEN: &str = "dry-form-part-7f3a9c51e2";

struct Server {
    address: String,
    model: String,
    key: Option<String>,
    values: Vec<(String, String)>,
}

/// One that asks this server from now on. Nothing is asked yet.
pub fn ask(model: &Model, values: &[(String, String)]) -> Result<Worker, Why> {
    let key = Some(&model.key_from).filter(|name| !name.is_empty()).map(|name| std::env::var(name).map_err(|_| Why::NoKey(name.clone()))).transpose()?;
    let values = values.iter().filter(|(_, value)| !value.is_empty()).cloned().collect();
    let server = Server { address: model.address.clone(), model: model.model.clone(), key, values };
    Ok(if model.api == "transcriptions" { Worker::Hears(Box::new(server)) } else { Worker::Speaks(Box::new(server)) })
}

impl Server {
    fn post(&self, path: &str, kind: &str, body: &[u8]) -> Result<Vec<u8>, Why> {
        let address = format!("{}/{path}", self.address);
        let is_here = super::is_here(&self.address);
        let mut asked = agent(self.address.starts_with("http://") && is_here).post(&address).header("Content-Type", kind);
        if let Some(key) = &self.key {
            asked = asked.header("Authorization", format!("Bearer {key}"));
        }
        let answer = asked.send(body).map_err(|why| Why::Failed(format!("{address} could not be reached: {why}")))?;
        let status = answer.status().as_u16();
        let mut given = Vec::new();
        answer.into_body().into_reader().take(MOST).read_to_end(&mut given).map_err(|why| Why::Failed(format!("{address}: {why}")))?;
        match status {
            200 => Ok(given),
            _ => {
                let said = String::from_utf8_lossy(&given).chars().take(200).collect::<String>();
                Err(Why::Failed(format!("{address} answered {status} {}", said.replace('\n', " ").trim().trim_end_matches('.'))))
            }
        }
    }
}

impl Hear for Server {
    fn hear(&mut self, phrase: &Sound, language: &str) -> Result<String, Why> {
        let tongue = language.split(['-', '_']).next().unwrap_or(language);
        let own = [("model".to_string(), self.model.clone()), ("language".to_string(), tongue.to_string())];
        let mut form = Vec::new();
        for (name, value) in own.iter().chain(self.values.iter().filter(|(name, _)| !["quiet", "loudness", "away"].contains(&name.as_str()))) {
            form.extend(format!("--{BETWEEN}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").into_bytes());
        }
        form.extend(format!("--{BETWEEN}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"said.wav\"\r\nContent-Type: audio/wav\r\n\r\n").into_bytes());
        form.extend(write(&resample(&phrase.samples, phrase.rate, RATE), RATE));
        form.extend(format!("\r\n--{BETWEEN}--\r\n").into_bytes());
        let given = self.post("audio/transcriptions", &format!("multipart/form-data; boundary={BETWEEN}"), &form)?;
        let read: Option<Value> = serde_json::from_slice(&given).ok();
        read.and_then(|read| read["text"].as_str().map(str::to_string)).ok_or_else(|| Why::Failed(format!("{} gave no text", self.address)))
    }
}

impl Speak for Server {
    fn say(&mut self, what: &Say, give: &mut dyn FnMut(Sound) -> bool) -> Result<(), Why> {
        let mut asked = json!({ "model": self.model, "input": what.words, "response_format": "wav" });
        for (name, value) in &self.values {
            // A number goes as a number.
            asked[name] = value.parse::<f64>().ok().filter(|number| number.is_finite()).map_or_else(|| json!(value), |number| json!(number));
        }
        let given = self.post("audio/speech", "application/json", asked.to_string().as_bytes())?;
        give(read(&given).map_err(|why| Why::Failed(format!("{}: {why}", self.address)))?);
        Ok(())
    }
}
