//! out.rs: what the Mac gives: words on the clipboard, a notice, words said.

use std::ptr::NonNull;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use block2::RcBlock;
use channels::sound::{Clip, SPEECH_RATE};
use channels::{Ask, Got, Sense, Soon, State};
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::NSPasteboardTypeString;
use objc2_avf_audio::{AVAudioBuffer, AVAudioPCMBuffer, AVSpeechSynthesizer, AVSpeechUtterance};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotificationRequest, UNNotificationSettings, UNUserNotificationCenter,
};

use crate::given::Board;
use crate::{A_PERSON, SOON, answer, said};

/// Longer than this without a part, and the voice is asked whether it is done.
const BETWEEN_PARTS: Duration = Duration::from_millis(250);

pub struct Copy(pub Board);
pub struct Notice;
pub struct Speech {
    /// False: the words are made into a sound clip that nobody hears.
    pub aloud: bool,
}

impl Sense for Copy {
    fn name(&self) -> &'static str {
        "copy"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { State::Ready })
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let board = self.0.open();
            board.clearContents();
            // SAFETY: a constant of the framework.
            let is_there = board.setString_forType(&NSString::from_str(&ask.words), unsafe { NSPasteboardTypeString });
            if !is_there {
                return Err("the clipboard did not take the words".into());
            }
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
            match allowed() {
                Err(why) => State::NotHere(why),
                Ok(UNAuthorizationStatus::NotDetermined) => State::WillAsk("macOS asks once before this app may show notices".into()),
                Ok(UNAuthorizationStatus::Denied) => State::Refused("notices are off for this app (System Settings, Notifications)".into()),
                Ok(_) => State::Ready,
            }
        })
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            allowed()?;
            let center = UNUserNotificationCenter::currentNotificationCenter();
            let (send, receive) = channel();
            let answered = RcBlock::new(move |yes: Bool, problem: *mut NSError| {
                // SAFETY: null or a live error.
                let _ = send.send(unsafe { said(problem) }.map_or(Ok(yes.as_bool()), Err));
            });
            center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &answered);
            if !answer(&receive, A_PERSON, "the question")? {
                return Err("notices were not allowed".into());
            }
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str("dry"));
            content.setBody(&NSString::from_str(&ask.words));
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str("dry-try"), &content, None);
            let (send, receive) = channel();
            let taken = RcBlock::new(move |problem: *mut NSError| {
                // SAFETY: null or a live error.
                let _ = send.send(unsafe { said(problem) }.map_or(Ok(()), Err));
            });
            center.addNotificationRequest_withCompletionHandler(&request, Some(&taken));
            answer(&receive, SOON, "the notice")?;
            Ok(Got::words(format!("given to macOS: {} (while this app is in front it goes straight to Notification Center)", ask.words)))
        })
    }
}

/// Where notices stand. A program that is no bundled app has none, and asking would end it.
fn allowed() -> Result<UNAuthorizationStatus, String> {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return Err("only an app in a bundle of its own may show notices: build it with app.sh".into());
    }
    let (send, receive) = channel();
    let came = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        // SAFETY: live inside this call.
        let _ = send.send(Ok(unsafe { settings.as_ref() }.authorizationStatus()));
    });
    UNUserNotificationCenter::currentNotificationCenter().getNotificationSettingsWithCompletionHandler(&came);
    answer(&receive, SOON, "Notification Center")
}

impl Sense for Speech {
    fn name(&self) -> &'static str {
        "speech"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { State::Ready })
    }

    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async { if self.aloud { say(&ask.words) } else { into_clip(&ask.words) } })
    }
}

fn utterance(words: &str) -> Retained<AVSpeechUtterance> {
    // SAFETY: plain init from words.
    unsafe { AVSpeechUtterance::initWithString(AVSpeechUtterance::alloc(), &NSString::from_str(words)) }
}

fn say(words: &str) -> Result<Got, String> {
    let started = Instant::now();
    // SAFETY: the speaker is kept until it is silent again.
    unsafe {
        let speaker = AVSpeechSynthesizer::new();
        speaker.speakUtterance(&utterance(words));
        while !speaker.isSpeaking() {
            if started.elapsed() > SOON {
                return Err("the Mac did not start to speak".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        while speaker.isSpeaking() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    Ok(Got::words(format!("said: {words}")).with("length", format!("{:.1} s", started.elapsed().as_secs_f32())))
}

/// The words as sound that is never played.
fn into_clip(words: &str) -> Result<Got, String> {
    let (send, receive) = channel();
    let part = RcBlock::new(move |buffer: NonNull<AVAudioBuffer>| {
        // SAFETY: live inside this call; what is not plain sound is passed over.
        let _ = send.send(unsafe { buffer.as_ref() }.downcast_ref::<AVAudioPCMBuffer>().map(samples));
    });
    // SAFETY: the block the method documents; the speaker is kept until the last part has come.
    let speaker = unsafe { AVSpeechSynthesizer::new() };
    unsafe { speaker.writeUtterance_toBufferCallback(&utterance(words), RcBlock::as_ptr(&part)) };
    let started = Instant::now();
    let mut first_after = None;
    let mut clip = Clip { rate: SPEECH_RATE, samples: Vec::new() };
    let mut heard_at = Instant::now();
    loop {
        match receive.recv_timeout(BETWEEN_PARTS) {
            // An empty part is how Apple says that was all, but macOS 27 does not always send one.
            Ok(Some(came)) if came.samples.is_empty() => break,
            Ok(Some(came)) => {
                first_after.get_or_insert_with(|| started.elapsed());
                clip.rate = came.rate;
                clip.samples.extend(came.samples);
                heard_at = Instant::now();
            }
            Ok(None) => return Err("the voice gave sound in a form this does not read".into()),
            Err(RecvTimeoutError::Timeout) if first_after.is_some() && unsafe { !speaker.isSpeaking() } => break,
            Err(RecvTimeoutError::Timeout) if heard_at.elapsed() < SOON => {}
            Err(_) => return Err(format!("the voice stopped before the end, after {:.1} s of sound", clip.seconds())),
        }
    }
    let clip = clip.at_rate(SPEECH_RATE);
    Ok(Got::of("audio/wav", clip.wav())
        .with("length", format!("{:.1} s", clip.seconds()))
        .with("level", format!("{:.0} dB", clip.level()))
        .with("first sound after", format!("{} ms", first_after.unwrap_or_default().as_millis())))
}

/// The first voice of a part, whichever of Apple's two number forms it is in.
fn samples(buffer: &AVAudioPCMBuffer) -> Clip {
    // SAFETY: each pointer is null or holds `frameLength` numbers, as Apple documents.
    unsafe {
        let rate = buffer.format().sampleRate() as u32;
        let count = buffer.frameLength() as usize;
        let (floats, whole) = (buffer.floatChannelData(), buffer.int16ChannelData());
        let samples = if count == 0 {
            Vec::new()
        } else if !floats.is_null() {
            std::slice::from_raw_parts((*floats).as_ptr(), count).to_vec()
        } else if !whole.is_null() {
            std::slice::from_raw_parts((*whole).as_ptr(), count).iter().map(|sample| *sample as f32 / i16::MAX as f32).collect()
        } else {
            Vec::new()
        };
        Clip { rate, samples }
    }
}
