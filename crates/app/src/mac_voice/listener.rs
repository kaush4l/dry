//! The microphone into words, on this Mac alone: the recogniser is held to the device
//! (`setRequiresOnDeviceRecognition`), so no sound leaves it.
//!
//! ```text
//!   AVAudioEngine ──a buffer, some ten a second──► the tap ──► the level
//!    (its own thread)                               └──► the request of the task that runs now
//!   the task ──► result (the main thread) ──► a channel ──► heard(): Turns ──► phrases
//! ```
//!
//! A task may run for a minute, so one follows another, in a pause when there is one
//! (`dry_core::voice::Turns` says when). The next is given the last moment of the sound too: a word
//! may have begun there, or the sound of one had to end in the middle of what is said.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dry_core::voice::{self, Away, Can, Heard, GIVES_AGAIN, LANGUAGES, Listen, Listener, Turns, WAITS_FOR_THE_LAST, Why};
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{AnyThread, sel};
use objc2_avf_audio::{AVAudioEngine, AVAudioPCMBuffer, AVAudioTime};
use objc2_foundation::{NSArray, NSCopying, NSError, NSLocale, NSString};
use objc2_speech::{SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionResult, SFSpeechRecognitionTask, SFSpeechRecognizer};

use super::allowed;

/// How many samples a buffer is asked to hold: about a tenth of a second or less.
const BUFFER: u32 = 2_048;
/// How many tasks in a row may fail before the listening is given up.
const FAILURES: usize = 3;
/// The recogniser's way to say that it heard nothing: nothing is wrong.
const HEARD_NOTHING: isize = 1_110;

/// A result of the task of this number, or its end.
enum Came {
    Result { number: usize, words: String, is_last: bool, ends_a_phrase: bool },
    Over { number: usize, problem: Option<String> },
}

/// What the engine's own thread works with.
#[derive(Default)]
struct Sound {
    request: Option<Moved<SFSpeechAudioBufferRecognitionRequest>>,
    recent: VecDeque<(Moved<AVAudioPCMBuffer>, Duration)>,
    levels: Vec<f32>,
}

/// An object of Apple's that is handed from the main thread to the engine's.
struct Moved<T>(Retained<T>);
// SAFETY: a request takes sound from any thread (that is what it is made for), and a buffer kept here
// is a copy nobody else holds. Both are used only under the lock of `Sound`.
unsafe impl<T> Send for Moved<T> {}

/// The engine while it runs, and the tasks its sound goes to.
struct Open {
    engine: Retained<AVAudioEngine>,
    recogniser: Retained<SFSpeechRecognizer>,
    sound: Arc<Mutex<Sound>>,
    /// The tasks not over yet, by their number.
    tasks: Vec<(usize, Retained<SFSpeechRecognitionTask>)>,
    turns: Turns,
    failures: usize,
    /// Since when it is asked to stop.
    stops: Option<Duration>,
    send: Sender<Came>,
    came: Receiver<Came>,
}

enum State {
    Closed,
    /// The system asks the person.
    Asking(Receiver<Option<Why>>),
    Open(Open),
}

pub struct Microphone {
    state: State,
    ask: Listen,
    began: Instant,
    /// What is told at the next look, whatever the state.
    ready: Vec<Heard>,
    /// The recogniser of the language last looked at: to make one takes a moment.
    known: RefCell<Option<(String, Option<Retained<SFSpeechRecognizer>>)>>,
}

impl Microphone {
    pub fn new() -> Microphone {
        Microphone { state: State::Closed, ask: Listen { language: String::new(), expects: Vec::new(), is_long: false, goes_on: false }, began: Instant::now(), ready: Vec::new(), known: RefCell::new(None) }
    }

    /// The recogniser of a language, when this Mac has one that needs no other computer.
    fn recogniser(&self, language: &str) -> Result<Retained<SFSpeechRecognizer>, Why> {
        let mut known = self.known.borrow_mut();
        if known.as_ref().is_none_or(|(of, recogniser)| of != language || recogniser.is_none()) {
            let locale = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(language));
            // SAFETY: plain init; it reads which languages are here.
            let made = unsafe { SFSpeechRecognizer::initWithLocale(SFSpeechRecognizer::alloc(), &locale) };
            *known = Some((language.to_string(), made.filter(|made| unsafe { made.supportsOnDeviceRecognition() })));
        }
        let name = || LANGUAGES.iter().find(|(code, _)| *code == language).map_or(language, |(_, name)| name).to_string();
        known.as_ref().and_then(|(_, recogniser)| recogniser.clone()).ok_or_else(|| Why::NotThisLanguage(name()))
    }

    fn open(&mut self) -> Result<(), Why> {
        let recogniser = self.recogniser(&self.ask.language)?;
        let sound = Arc::new(Mutex::new(Sound::default()));
        let engine = started(&sound)?;
        let (send, came) = channel();
        let mut open = Open { engine, recogniser, sound, tasks: Vec::new(), turns: Turns::default(), failures: 0, stops: None, send, came };
        open.next_turn(&self.ask, self.began.elapsed());
        self.state = State::Open(open);
        Ok(())
    }

    /// Go on once the person answered the system. An answer that never comes is waited for.
    fn answered(&mut self) {
        let State::Asking(answer) = &self.state else { return };
        let why = match answer.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Some(Why::RecognitionOff),
            Ok(why) => why,
        };
        self.state = State::Closed;
        if let Some(why) = why.or_else(|| self.open().err()) {
            self.ready.push(Heard::Ended(Some(why)));
        }
    }
}

impl Listener for Microphone {
    fn can(&self, language: &str) -> Can {
        match allowed::now() {
            Can::NotHere(why) => Can::NotHere(why),
            may => self.recogniser(language).map_or_else(Can::NotHere, |_| may),
        }
    }

    fn goes_to(&self, _: &str) -> Option<Away> {
        None
    }

    fn start(&mut self, ask: &Listen) -> Result<(), Why> {
        self.state = State::Closed;
        self.ready.clear();
        self.ask = ask.clone();
        match self.can(&ask.language) {
            Can::NotHere(why) => Err(why),
            Can::Ready => self.open(),
            Can::WillAsk => {
                self.state = State::Asking(allowed::ask());
                Ok(())
            }
        }
    }

    fn heard(&mut self) -> Vec<Heard> {
        self.answered();
        let now = self.began.elapsed();
        let mut heard = std::mem::take(&mut self.ready);
        if let State::Open(open) = &mut self.state {
            heard.extend(open.heard(&self.ask, now));
        }
        // What was said last is all: the engine and its tasks go.
        if matches!(heard.last(), Some(Heard::Ended(_))) {
            self.state = State::Closed;
        }
        heard
    }

    fn stop(&mut self) {
        match &mut self.state {
            State::Closed => {}
            State::Asking(_) => {
                self.state = State::Closed;
                self.ready.push(Heard::Ended(None));
            }
            State::Open(open) => open.stop(self.began.elapsed()),
        }
    }
}

impl Open {
    fn heard(&mut self, ask: &Listen, now: Duration) -> Vec<Heard> {
        let levels = std::mem::take(&mut locked(&self.sound).levels);
        levels.iter().for_each(|level| self.turns.level(*level, now));
        let mut heard: Vec<Heard> = levels.into_iter().map(Heard::Level).collect();
        while let Ok(came) = self.came.try_recv() {
            if let Some(why) = self.take(came, now) {
                heard.extend(self.turns.take(now));
                heard.push(Heard::Ended(Some(why)));
                return heard;
            }
        }
        heard.extend(self.turns.take(now));
        if let Some(stops) = self.stops {
            if self.turns.are_over() || now.saturating_sub(stops) > WAITS_FOR_THE_LAST {
                heard.push(Heard::Ended(None));
            }
            return heard;
        }
        // Another microphone was plugged in, or this one taken out: the engine stops by itself.
        // SAFETY: only asks whether it runs.
        if !unsafe { self.engine.isRunning() } {
            closed(&self.engine);
            match started(&self.sound) {
                Ok(engine) => self.engine = engine,
                Err(why) => {
                    heard.push(Heard::Ended(Some(why)));
                    return heard;
                }
            }
        }
        if self.turns.is_due(now) {
            self.next_turn(ask, now);
        }
        heard
    }

    /// Take a result in. Some: it cannot go on.
    fn take(&mut self, came: Came, now: Duration) -> Option<Why> {
        match came {
            Came::Result { number, words, is_last, ends_a_phrase } => {
                self.failures = 0;
                self.turns.result(number, &words, is_last, ends_a_phrase, now);
                self.forget(number, is_last);
                None
            }
            Came::Over { number, problem } => {
                self.turns.over(number, now);
                self.forget(number, true);
                self.failures = if problem.is_some() { self.failures + 1 } else { 0 };
                problem.filter(|_| self.failures >= FAILURES).map(Why::Failed)
            }
        }
    }

    fn forget(&mut self, number: usize, is_over: bool) {
        self.tasks.retain(|(of, _)| !is_over || *of != number);
    }

    /// Begin a task, and give it the sound from now on; the one before it is asked to end.
    fn next_turn(&mut self, ask: &Listen, now: Duration) {
        let request = asked(ask);
        let before = {
            let mut sound = locked(&self.sound);
            for (buffer, _) in &sound.recent {
                // SAFETY: a copy of what the microphone gave, in its own form.
                unsafe { request.appendAudioPCMBuffer(&buffer.0) };
            }
            sound.request.replace(Moved(request.clone()))
        };
        if let Some(before) = before {
            // SAFETY: it says that no more sound comes, once.
            unsafe { before.0.endAudio() };
        }
        let number = self.turns.begin(now);
        let send = self.send.clone();
        let came = RcBlock::new(move |result: *mut SFSpeechRecognitionResult, problem: *mut NSError| {
            // SAFETY: each is null or live inside this call.
            let (result, problem) = unsafe { (result.as_ref(), problem.as_ref()) };
            // (Nobody hears it when the microphone was closed meanwhile.)
            let _ = send.send(told(number, result, problem));
        });
        // SAFETY: a request made for this, and the block the method documents. The recogniser calls it
        // on the main thread, unless it is given another queue.
        let task = unsafe { self.recogniser.recognitionTaskWithRequest_resultHandler(&request, &came) };
        self.tasks.push((number, task));
    }

    /// Close the microphone now. What was said until now still comes.
    fn stop(&mut self, now: Duration) {
        if self.stops.is_some() {
            return;
        }
        self.stops = Some(now);
        closed(&self.engine);
        self.turns.end(now);
        if let Some(request) = locked(&self.sound).request.take() {
            // SAFETY: it says that no more sound comes, once.
            unsafe { request.0.endAudio() };
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        closed(&self.engine);
        for (_, task) in &self.tasks {
            // SAFETY: a task may be given up at any time.
            unsafe { task.cancel() };
        }
    }
}

/// The lock's own poison means only that a thread panicked with it; the sound is as good as before.
fn locked(sound: &Mutex<Sound>) -> MutexGuard<'_, Sound> {
    sound.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An engine that runs, with the microphone's sound going into `sound`.
fn started(sound: &Arc<Mutex<Sound>>) -> Result<Retained<AVAudioEngine>, Why> {
    let sound = sound.clone();
    opened(move |buffer| took(buffer, &sound))
}

/// An engine that runs, and gives each buffer of the microphone's, on its own thread. Only once the
/// person allowed it.
pub(super) fn opened(takes: impl Fn(&AVAudioPCMBuffer) + 'static) -> Result<Retained<AVAudioEngine>, Why> {
    // SAFETY: the person allowed the microphone. The tap is put on the one bus the input has, in the
    // form it has already, and only where there is one: Apple's code ends the program otherwise.
    unsafe {
        let engine = AVAudioEngine::new();
        let input = engine.inputNode();
        let form = input.inputFormatForBus(0);
        if form.sampleRate() <= 0. || form.channelCount() == 0 {
            return Err(Why::NoMicrophone);
        }
        let tap = RcBlock::new(move |buffer: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| takes(buffer.as_ref()));
        input.installTapOnBus_bufferSize_format_block(0, BUFFER, None, RcBlock::as_ptr(&tap));
        engine.prepare();
        engine.startAndReturnError().map_err(|error| Why::Failed(error.localizedDescription().to_string()))?;
        Ok(engine)
    }
}

/// Stop the engine and take the tap off, so that the system's own sign for the microphone goes too.
pub(super) fn closed(engine: &AVAudioEngine) {
    // SAFETY: to stop one that is stopped, or take a tap off where none is, does nothing.
    unsafe {
        engine.inputNode().removeTapOnBus(0);
        engine.stop();
    }
}

/// A buffer came, on the engine's thread: it goes to the task that runs, and its level is kept.
fn took(buffer: &AVAudioPCMBuffer, sound: &Mutex<Sound>) {
    let (samples, lasts) = samples(buffer);
    let level = voice::level(samples);
    // The engine may use the buffer again: what is kept is a copy.
    let copy = buffer.copy();
    let mut sound = locked(sound);
    if let Some(request) = &sound.request {
        // SAFETY: sound in a form the recogniser takes, as the microphone gives it.
        unsafe { request.0.appendAudioPCMBuffer(buffer) };
    }
    sound.levels.push(level);
    sound.recent.push_back((Moved(copy), lasts));
    let kept = |sound: &Sound| sound.recent.iter().map(|(_, lasts)| *lasts).sum::<Duration>();
    while sound.recent.len() > 1 && kept(&sound) > GIVES_AGAIN {
        sound.recent.pop_front();
    }
}

/// The first channel of a buffer, and how long it lasts.
pub(super) fn samples(buffer: &AVAudioPCMBuffer) -> (&[f32], Duration) {
    // SAFETY: the pointer is null, or to one pointer for each channel, each to `frameLength` samples,
    // `stride` apart, as Apple documents. A stride of 1 is one channel after another.
    unsafe {
        let count = buffer.frameLength() as usize;
        let lasts = Duration::from_secs_f64(count as f64 / buffer.format().sampleRate().max(1.));
        let channels = buffer.floatChannelData();
        if channels.is_null() || count == 0 {
            return (&[], lasts);
        }
        (std::slice::from_raw_parts((*channels).as_ptr(), count * buffer.stride().max(1) as usize), lasts)
    }
}

fn asked(ask: &Listen) -> Retained<SFSpeechAudioBufferRecognitionRequest> {
    let expects: Vec<Retained<NSString>> = ask.expects.iter().map(|words| NSString::from_str(words)).collect();
    // SAFETY: plain settings of a new request.
    unsafe {
        let request = SFSpeechAudioBufferRecognitionRequest::new();
        request.setRequiresOnDeviceRecognition(true);
        request.setShouldReportPartialResults(true);
        request.setContextualStrings(&NSArray::from_retained_slice(&expects));
        // (Since macOS 13.)
        if request.respondsToSelector(sel!(setAddsPunctuation:)) {
            request.setAddsPunctuation(true);
        }
        request
    }
}

/// What the recogniser told of the task `number`.
fn told(number: usize, result: Option<&SFSpeechRecognitionResult>, problem: Option<&NSError>) -> Came {
    if let Some(result) = result {
        // SAFETY: plain readings of a live result.
        let (words, is_last, ends_a_phrase) = unsafe { (result.bestTranscription().formattedString(), result.isFinal(), result.speechRecognitionMetadata().is_some()) };
        return Came::Result { number, words: words.to_string(), is_last, ends_a_phrase };
    }
    let problem = problem.filter(|problem| problem.code() != HEARD_NOTHING);
    Came::Over { number, problem: problem.map(|problem| problem.localizedDescription().to_string().trim_end_matches('.').to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_microphone_that_may_not_ask_opens_nothing_and_says_why() {
        let mut microphone = Microphone::new();
        let ask = Listen { language: "en-US".into(), expects: vec!["hey dry".into()], is_long: false, goes_on: false };
        assert_eq!(microphone.can("en-US"), Can::NotHere(Why::NotAnApp));
        assert_eq!(microphone.start(&ask), Err(Why::NotAnApp));
        microphone.stop();
        assert_eq!(microphone.heard(), []);
        assert_eq!(microphone.goes_to("en-US"), None);
    }

    #[test]
    fn a_language_no_mac_knows_is_named_to_the_person() {
        assert_eq!(Microphone::new().recogniser("xx-XX").err(), Some(Why::NotThisLanguage("xx-XX".into())));
    }
}
