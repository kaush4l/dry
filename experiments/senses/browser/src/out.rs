//! out.rs: what the page gives: words on the clipboard, a notice, words said aloud.

use channels::{Ask, Got, Sense, Soon, State};
use wasm_bindgen::JsCast;
use web_sys::{Notification, NotificationOptions, NotificationPermission, SpeechSynthesisUtterance};

use crate::page::{event, has, navigator, now, said, wait_for, window};

pub struct Copy;
pub struct Notice;
/// Its loudness, 0 to 1: a test says its words at 0.
pub struct Speech(pub f32);

impl Sense for Copy {
    fn name(&self) -> &'static str {
        "copy"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { if has(&navigator(), "clipboard") { State::Ready } else { State::NotHere("this page may not write the clipboard".into()) } })
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            wait_for(Ok(navigator().clipboard().write_text(&ask.words))).await?;
            Ok(Got::words(format!("copied: {}", ask.words)).with("letters", ask.words.chars().count()))
        })
    }
}

impl Sense for Notice {
    fn name(&self) -> &'static str {
        "notification"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async {
            if !has(&window(), "Notification") {
                return State::NotHere("this browser shows no notices (an iPhone's does only for a page on the home screen)".into());
            }
            match Notification::permission() {
                NotificationPermission::Granted => State::Ready,
                NotificationPermission::Denied => State::Refused("notices are off for this page; the browser's site settings turn them on".into()),
                _ => State::WillAsk("the browser asks before this page may show notices".into()),
            }
        })
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let answer = wait_for(Notification::request_permission()).await?;
            if answer.as_string().as_deref() != Some("granted") {
                return Err("notices were not allowed".into());
            }
            let options = NotificationOptions::new();
            options.set_body(&ask.words);
            let notice = Notification::new_with_options("dry", &options).map_err(said)?;
            // The browser says whether the system took it.
            let came = event(&notice, &["show", "error"], 5_000).await?;
            if came.type_() == "error" {
                return Err("the system did not show it: notices may be off for the browser itself".into());
            }
            Ok(Got::words(format!("shown: {}", ask.words)))
        })
    }
}

impl Sense for Speech {
    fn name(&self) -> &'static str {
        "speech"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { if has(&window(), "speechSynthesis") { State::Ready } else { State::NotHere("this browser has no voice".into()) } })
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let speaker = window().speech_synthesis().map_err(said)?;
            let voices = speaker.get_voices().length();
            let words = SpeechSynthesisUtterance::new_with_text(&ask.words).map_err(said)?;
            words.set_volume(self.0);
            let asked = now();
            speaker.speak(&words);
            let came = event(words.unchecked_ref(), &["start", "error"], 5_000).await?;
            if came.type_() == "error" {
                return Err(format!("the browser could not say it ({voices} voices)"));
            }
            let started = now();
            event(words.unchecked_ref(), &["end", "error"], 60_000).await?;
            Ok(Got::words(format!("said: {}", ask.words))
                .with("voices", voices)
                .with("first sound after", format!("{:.0} ms", started - asked))
                .with("length", format!("{:.1} s", (now() - started) / 1000.0)))
        })
    }
}
