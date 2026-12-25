//! Words into one of this Mac's voices. It asks the person nothing, and sends nothing away.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use dry_core::voice::{Can, Said, Say, Speaker, Voice, Why, byte_of, same_tongue};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_avf_audio::{AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesizer, AVSpeechSynthesizerDelegate, AVSpeechUtterance};
use objc2_foundation::{NSRange, NSString};

/// What came of the utterance spoken now.
#[derive(Default)]
struct Told {
    /// Which it is, by its address: what still comes of one before it is passed over.
    of: usize,
    words: String,
    said: Vec<Said>,
}

define_class!(
    // SAFETY: `NSObject` asks nothing of a class made from it, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "DryVoiceEar"]
    #[ivars = Arc<Mutex<Told>>]
    /// Hears from the synthesizer how far it is.
    struct Ear;

    unsafe impl NSObjectProtocol for Ear {}

    unsafe impl AVSpeechSynthesizerDelegate for Ear {
        #[unsafe(method(speechSynthesizer:didStartSpeechUtterance:))]
        fn began(&self, _: &AVSpeechSynthesizer, utterance: &AVSpeechUtterance) {
            self.tells(utterance, |_| Said::Began);
        }

        #[unsafe(method(speechSynthesizer:didFinishSpeechUtterance:))]
        fn finished(&self, _: &AVSpeechSynthesizer, utterance: &AVSpeechUtterance) {
            self.tells(utterance, |_| Said::Ended);
        }

        #[unsafe(method(speechSynthesizer:didCancelSpeechUtterance:))]
        fn cancelled(&self, _: &AVSpeechSynthesizer, utterance: &AVSpeechUtterance) {
            self.tells(utterance, |_| Said::Ended);
        }

        #[unsafe(method(speechSynthesizer:willSpeakRangeOfSpeechString:utterance:))]
        fn comes_to(&self, _: &AVSpeechSynthesizer, word: NSRange, utterance: &AVSpeechUtterance) {
            self.tells(utterance, |words| Said::At(byte_of(words, word.location)));
        }
    }
);

impl Ear {
    fn new(told: Arc<Mutex<Told>>) -> Retained<Ear> {
        let this = Ear::alloc().set_ivars(told);
        // SAFETY: `init` of `NSObject`, on a new object whose values are set.
        unsafe { msg_send![super(this), init] }
    }

    fn tells(&self, utterance: &AVSpeechUtterance, what: impl FnOnce(&str) -> Said) {
        let mut told = locked(self.ivars());
        if told.of == address(utterance) {
            let said = what(&told.words);
            told.said.push(said);
        }
    }
}

pub struct MacVoice {
    synthesizer: Retained<AVSpeechSynthesizer>,
    told: Arc<Mutex<Told>>,
    /// The synthesizer does not keep the one that hears it: kept here.
    _ear: Retained<Ear>,
}

impl MacVoice {
    pub fn new() -> MacVoice {
        let told = Arc::new(Mutex::new(Told::default()));
        let ear = Ear::new(told.clone());
        // SAFETY: plain init; the ear lives as long as the synthesizer does.
        let synthesizer = unsafe { AVSpeechSynthesizer::new() };
        unsafe { synthesizer.setDelegate(Some(ProtocolObject::from_ref(&*ear))) };
        MacVoice { synthesizer, told, _ear: ear }
    }
}

impl Speaker for MacVoice {
    fn can(&self) -> Can {
        // SAFETY: only asks for the voice of the Mac's own language.
        match unsafe { AVSpeechSynthesisVoice::voiceWithLanguage(None) } {
            Some(_) => Can::Ready,
            None => Can::NotHere(Why::NoVoice),
        }
    }

    fn voices(&self) -> Vec<Voice> {
        // SAFETY: plain readings of the list of voices.
        let voices = unsafe { AVSpeechSynthesisVoice::speechVoices() };
        let read = |voice: Retained<AVSpeechSynthesisVoice>| unsafe { Voice { id: voice.identifier().to_string(), name: voice.name().to_string(), language: voice.language().to_string() } };
        voices.iter().map(read).collect()
    }

    fn say(&mut self, what: &Say) -> Result<(), Why> {
        self.stop();
        let utterance = utterance(what)?;
        *locked(&self.told) = Told { of: address(&utterance), words: what.words.clone(), said: Vec::new() };
        // SAFETY: a new utterance, given once.
        unsafe { self.synthesizer.speakUtterance(&utterance) };
        Ok(())
    }

    fn said(&mut self) -> Vec<Said> {
        std::mem::take(&mut locked(&self.told).said)
    }

    fn stop(&mut self) {
        *locked(&self.told) = Told::default();
        // SAFETY: to stop one that is silent does nothing.
        unsafe { self.synthesizer.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate) };
    }
}

/// The words, in the voice and at the speed asked for.
pub fn utterance(what: &Say) -> Result<Retained<AVSpeechUtterance>, Why> {
    // SAFETY: plain init and settings of a new utterance; the rate is inside its bounds.
    unsafe {
        let named = |name: &String| AVSpeechSynthesisVoice::speechVoices().iter().find(|voice| voice.name().to_string() == *name && same_tongue(&voice.language().to_string(), &what.language));
        let own = || AVSpeechSynthesisVoice::voiceWithLanguage(Some(&NSString::from_str(&what.language)));
        // One picked for another language, or gone since: the language's own.
        let voice = what.voice.as_ref().and_then(named).or_else(own).ok_or(Why::NoVoice)?;
        let utterance = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(&what.words));
        utterance.setVoice(Some(&voice));
        utterance.setRate(rate(what.speed));
        Ok(utterance)
    }
}

/// Apple's number for a speed, as measured on macOS 27 (`check.rs`) with a voice of the system's:
/// 0.5 is the voice's own, and it is no straight line. None is slower than about 0.55.
const RATES: [(f32, f32); 9] = [(0.55, 0.), (0.67, 0.1), (0.77, 0.25), (0.91, 0.4), (1., 0.5), (1.25, 0.54), (1.5, 0.585), (1.75, 0.635), (2., 0.67)];

fn rate(speed: f32) -> f32 {
    let speed = speed.clamp(RATES[0].0, RATES[RATES.len() - 1].0);
    let between = RATES.windows(2).find(|pair| speed <= pair[1].0).unwrap_or(&RATES[RATES.len() - 2..]);
    let ((slow, from), (fast, to)) = (between[0], between[1]);
    from + (speed - slow) / (fast - slow) * (to - from)
}

fn address(utterance: &AVSpeechUtterance) -> usize {
    std::ptr::from_ref(utterance) as usize
}

fn locked(told: &Mutex<Told>) -> MutexGuard<'_, Told> {
    told.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(words: &str, speed: f32) -> Say {
        Say { words: words.into(), language: "en-US".into(), voice: None, speed, options: Vec::new() }
    }

    #[test]
    fn this_mac_has_a_voice_with_a_name_and_a_language() {
        let voice = MacVoice::new();
        assert_eq!(voice.can(), Can::Ready);
        let voices = voice.voices();
        assert!(voices.iter().any(|voice| same_tongue(&voice.language, "en-US")));
        assert!(voices.iter().all(|voice| !voice.name.is_empty() && !voice.id.is_empty()));
    }

    #[test]
    fn a_speed_becomes_apples_own_number_and_stays_inside_its_bounds() {
        assert_eq!([0.1, 0.55, 1., 1.5, 2., 9.].map(rate), [0., 0., 0.5, 0.585, 0.67, 0.67]);
        assert!((rate(1.125) - 0.52).abs() < 0.001);
    }

    #[test]
    fn a_voice_that_is_gone_gives_way_to_the_languages_own() {
        assert!(utterance(&Say { voice: Some("Nobody".into()), ..say("One.", 1.) }).is_ok());
        assert_eq!(utterance(&Say { language: "xx-XX".into(), ..say("One.", 1.) }).err(), Some(Why::NoVoice));
    }

    #[test]
    fn what_comes_of_words_said_before_is_passed_over() {
        let told = Arc::new(Mutex::new(Told::default()));
        let ear = Ear::new(told.clone());
        let (old, new) = (utterance(&say("Old.", 1.)).unwrap(), utterance(&say("New one.", 1.)).unwrap());
        *locked(&told) = Told { of: address(&new), words: "New one.".into(), said: Vec::new() };
        ear.tells(&old, |_| Said::Ended);
        ear.tells(&new, |words| Said::At(byte_of(words, 4)));
        assert_eq!(locked(&told).said, [Said::At(4)]);
    }
}
