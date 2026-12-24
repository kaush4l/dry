//! speaker.rs: words into one of the browser's voices. Only voices that are on this device: the
//! others send the words to their maker. The browser loads its list a moment after the page, so none
//! may be known at first.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dry_core::voice::{Can, Said, Say, Speaker, Voice, Why, byte_of, same_tongue};
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;
use web_sys::js_sys::Reflect;
use web_sys::{SpeechSynthesis, SpeechSynthesisEvent, SpeechSynthesisUtterance, SpeechSynthesisVoice};

#[derive(Default)]
pub struct PageVoice {
    said: Rc<RefCell<Vec<Said>>>,
    /// Which utterance is spoken now: what still comes of one before it is passed over.
    number: Rc<Cell<usize>>,
    /// Kept while it is spoken: a browser that lets go of it tells no end.
    now: Option<Utterance>,
}

struct Utterance {
    words: SpeechSynthesisUtterance,
    _calls: [Closure<dyn FnMut(SpeechSynthesisEvent)>; 4],
}

/// The browser still tells of one that was cancelled, a moment later: by then nobody hears it.
impl Drop for Utterance {
    fn drop(&mut self) {
        self.words.set_onstart(None);
        self.words.set_onboundary(None);
        self.words.set_onend(None);
        self.words.set_onerror(None);
    }
}

impl PageVoice {
    pub fn new() -> PageVoice {
        // To ask for the voices is what makes some browsers load them.
        let _ = here();
        PageVoice::default()
    }
}

impl Speaker for PageVoice {
    fn can(&self) -> Can {
        match synthesis() {
            None => Can::NotHere(Why::NotInThisBrowser),
            // (An empty list is one that is not loaded yet: that is seen when it is to speak.)
            Some(synthesis) if synthesis.get_voices().length() > 0 && here().is_empty() => Can::NotHere(Why::NoVoice),
            Some(_) => Can::Ready,
        }
    }

    fn voices(&self) -> Vec<Voice> {
        here().into_iter().map(|voice| Voice { id: voice.voice_uri(), name: voice.name(), language: voice.lang() }).collect()
    }

    fn say(&mut self, what: &Say) -> Result<(), Why> {
        self.stop();
        let synthesis = synthesis().ok_or(Why::NotInThisBrowser)?;
        let voice = voice_for(what).ok_or(Why::NoVoice)?;
        let words = SpeechSynthesisUtterance::new_with_text(&what.words).map_err(|_| Why::NotInThisBrowser)?;
        words.set_lang(&voice.lang());
        words.set_voice(Some(&voice));
        words.set_rate(what.speed);
        let calls = self.calls(&words, what.words.clone());
        synthesis.speak(&words);
        self.now = Some(Utterance { words, _calls: calls });
        Ok(())
    }

    fn said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.said.borrow_mut())
    }

    fn stop(&mut self) {
        self.number.set(self.number.get() + 1);
        self.said.borrow_mut().clear();
        if self.now.take().is_some()
            && let Some(synthesis) = synthesis()
        {
            synthesis.cancel();
        }
    }
}

impl PageVoice {
    /// Hear of this utterance: that it began, where it is, and that it ended, by itself or not.
    fn calls(&self, words: &SpeechSynthesisUtterance, text: String) -> [Closure<dyn FnMut(SpeechSynthesisEvent)>; 4] {
        let mine = self.number.get();
        let tell = |what: Box<dyn Fn(&SpeechSynthesisEvent) -> Said>| {
            let (said, number) = (self.said.clone(), self.number.clone());
            Closure::<dyn FnMut(SpeechSynthesisEvent)>::new(move |event: SpeechSynthesisEvent| {
                if number.get() == mine {
                    said.borrow_mut().push(what(&event));
                }
            })
        };
        let calls = [
            tell(Box::new(|_| Said::Began)),
            tell(Box::new(move |event| Said::At(byte_of(&text, event.char_index() as usize)))),
            tell(Box::new(|_| Said::Ended)),
            tell(Box::new(|_| Said::Ended)),
        ];
        words.set_onstart(Some(calls[0].as_ref().unchecked_ref()));
        words.set_onboundary(Some(calls[1].as_ref().unchecked_ref()));
        words.set_onend(Some(calls[2].as_ref().unchecked_ref()));
        words.set_onerror(Some(calls[3].as_ref().unchecked_ref()));
        calls
    }
}

/// What the browser speaks with; none: it has nothing.
fn synthesis() -> Option<SpeechSynthesis> {
    let window = web_sys::window()?;
    // (web-sys takes it for given: a browser without it gives nothing here.)
    let has = Reflect::has(&window, &"speechSynthesis".into()).unwrap_or(false);
    has.then(|| window.speech_synthesis().ok()).flatten()
}

/// The voices on this device.
fn here() -> Vec<SpeechSynthesisVoice> {
    let voices = synthesis().map(|synthesis| synthesis.get_voices()).unwrap_or_default();
    voices.iter().map(|voice| voice.unchecked_into::<SpeechSynthesisVoice>()).filter(SpeechSynthesisVoice::local_service).collect()
}

/// The one picked, when it speaks the language; or one of exactly it; or one of its other lands.
fn voice_for(what: &Say) -> Option<SpeechSynthesisVoice> {
    let mut voices = here();
    voices.retain(|voice| same_tongue(&voice.lang(), &what.language));
    let is_picked = |voice: &SpeechSynthesisVoice| Some(voice.name()) == what.voice;
    let is_exact = |voice: &SpeechSynthesisVoice| voice.lang().replace('_', "-").eq_ignore_ascii_case(&what.language);
    let at = voices.iter().position(is_picked).or_else(|| voices.iter().position(|voice| is_exact(voice) && voice.default())).or_else(|| voices.iter().position(is_exact)).unwrap_or(0);
    (at < voices.len()).then(|| voices.swap_remove(at))
}
