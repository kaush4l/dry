//! Whether this app may listen. macOS ends a program that asks for the microphone or the recogniser
//! and is not an app that says what for, so that is looked at first, and nothing is asked otherwise.

use std::sync::mpsc::{Receiver, Sender, channel};

use block2::RcBlock;
use dry_core::voice::{Can, Why};
use objc2::runtime::{AnyClass, Bool};
use objc2_avf_audio::{AVAudioApplication, AVAudioApplicationRecordPermission};
use objc2_foundation::{NSBundle, NSString};
use objc2_speech::{SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus};

/// What an app's Info.plist must say, in words for the person, before it may ask.
const SAYS_WHY: [&str; 2] = ["NSMicrophoneUsageDescription", "NSSpeechRecognitionUsageDescription"];

/// Whether it may listen, asking nobody.
pub fn now() -> Can {
    match (microphone(), recognition()) {
        (Can::NotHere(why), _) | (_, Can::NotHere(why)) => Can::NotHere(why),
        (Can::Ready, Can::Ready) => Can::Ready,
        _ => Can::WillAsk,
    }
}

/// The one half of it: whether it may use the microphone.
pub fn microphone() -> Can {
    if let Err(why) = may_ask(&NSBundle::mainBundle(), &SAYS_WHY[..1]) {
        return Can::NotHere(why);
    }
    // (macOS 13 has no such class, and no other way to ask that this app uses.)
    if AnyClass::get(c"AVAudioApplication").is_none() {
        return Can::NotHere(Why::NotBuilt);
    }
    // SAFETY: it only reads what the person decided before.
    match unsafe { AVAudioApplication::sharedInstance().recordPermission() } {
        AVAudioApplicationRecordPermission::Denied => Can::NotHere(Why::MicrophoneOff),
        AVAudioApplicationRecordPermission::Granted => Can::Ready,
        _ => Can::WillAsk,
    }
}

/// The other half: whether it may have what is heard turned into words.
pub fn recognition() -> Can {
    if let Err(why) = may_ask(&NSBundle::mainBundle(), &SAYS_WHY) {
        return Can::NotHere(why);
    }
    // SAFETY: as above.
    match unsafe { SFSpeechRecognizer::authorizationStatus() } {
        SFSpeechRecognizerAuthorizationStatus::Denied | SFSpeechRecognizerAuthorizationStatus::Restricted => Can::NotHere(Why::RecognitionOff),
        SFSpeechRecognizerAuthorizationStatus::Authorized => Can::Ready,
        _ => Can::WillAsk,
    }
}

/// Whether the system lets this program ask at all: it is an app in a folder of its own, and says why.
fn may_ask(bundle: &NSBundle, keys: &[&str]) -> Result<(), Why> {
    let is_app = bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app");
    if !is_app {
        return Err(Why::NotAnApp);
    }
    let says = |key: &str| bundle.objectForInfoDictionaryKey(&NSString::from_str(key)).and_then(|said| said.downcast::<NSString>().ok()).is_some_and(|said| said.length() > 0);
    match keys.iter().find(|key| !says(key)) {
        Some(key) => Err(Why::NotSaid(key.to_string())),
        None => Ok(()),
    }
}

/// Have the system ask the person, the one question after the other. What comes: nothing when both are
/// allowed, else why not. Only when `now` is not `NotHere`.
pub fn ask() -> Receiver<Option<Why>> {
    let (send, receive) = channel();
    ask_for_recognition(move |yes| match yes {
        true => ask_for_the_microphone(send.clone()),
        // (Nobody waits any more when the person stopped meanwhile.)
        false => drop(send.send(Some(Why::RecognitionOff))),
    });
    receive
}

/// The one question alone. `answered` is called on a thread of the system's.
pub fn ask_for_recognition(answered: impl Fn(bool) + 'static) {
    let told = RcBlock::new(move |status: SFSpeechRecognizerAuthorizationStatus| answered(status == SFSpeechRecognizerAuthorizationStatus::Authorized));
    // SAFETY: the app says what it wants it for (`now`), so the system asks and does not end it.
    unsafe { SFSpeechRecognizer::requestAuthorization(&told) };
}

/// Have the system ask for the microphone alone. Only when `microphone` is not `NotHere`.
pub fn ask_for_microphone() -> Receiver<Option<Why>> {
    let (send, receive) = channel();
    ask_for_the_microphone(send);
    receive
}

fn ask_for_the_microphone(send: Sender<Option<Why>>) {
    let answered = RcBlock::new(move |yes: Bool| drop(send.send((!yes.as_bool()).then_some(Why::MicrophoneOff))));
    // SAFETY: as above.
    unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&answered) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app's folder that holds only what macOS reads about it.
    fn app(name: &str, keys: &[&str]) -> (std::path::PathBuf, objc2::rc::Retained<NSBundle>) {
        let folder = std::env::temp_dir().join(format!("dry-voice-{name}-{}.app", std::process::id()));
        std::fs::create_dir_all(folder.join("Contents")).unwrap();
        let said: String = keys.iter().map(|key| format!("<key>{key}</key><string>To hear you.</string>")).collect();
        std::fs::write(folder.join("Contents/Info.plist"), format!("<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>test.{name}</string>{said}</dict></plist>")).unwrap();
        let bundle = NSBundle::bundleWithPath(&NSString::from_str(folder.to_str().unwrap())).unwrap();
        (folder, bundle)
    }

    #[test]
    fn a_program_that_is_no_app_is_told_so_and_asks_nobody() {
        assert_eq!(now(), Can::NotHere(Why::NotAnApp));
    }

    #[test]
    fn an_app_may_ask_only_when_it_says_what_for() {
        let cases = [("mute", vec![], Err(Why::NotSaid(SAYS_WHY[0].into()))), ("half", vec![SAYS_WHY[0]], Err(Why::NotSaid(SAYS_WHY[1].into()))), ("open", SAYS_WHY.to_vec(), Ok(()))];
        for (name, keys, may) in cases {
            let (folder, bundle) = app(name, &keys);
            assert_eq!(may_ask(&bundle, &SAYS_WHY), may, "{name}");
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn both_makers_of_the_app_say_what_the_microphone_is_for() {
        for made in [include_str!("../../../../scripts/app.sh"), include_str!("../../mac/Info.plist")] {
            assert!(SAYS_WHY.iter().all(|key| made.contains(key)));
        }
    }

    #[test]
    fn the_person_is_told_that_the_model_is_given_the_words_before_they_send_them() {
        assert!(dry_core::voice::Settings::default().mends, "without it the sentence says too much");
        for made in [include_str!("../../../../scripts/app.sh"), include_str!("../../mac/Info.plist")] {
            assert!(made.contains("is given the words you dictate, to mend them before you send them"));
        }
    }
}
