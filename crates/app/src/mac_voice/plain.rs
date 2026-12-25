//! The microphone and the loudspeaker as sound alone, for a model that hears or speaks
//! (`crates/app/src/models`): no recogniser and no voice of the system's.

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

use block2::RcBlock;
use dry_core::voice::{Can, Loudspeaker, Microphone, Sound, Why};
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_avf_audio::{AVAudioEngine, AVAudioFormat, AVAudioPCMBuffer, AVAudioPlayerNode, AVAudioPlayerNodeCompletionCallbackType};
use objc2_foundation::NSError;

use super::allowed;
use super::listener::{closed, opened, samples};

/// The microphone of this Mac. The system asks for it alone, not for its recogniser.
pub struct PlainMicrophone(Microphones);

enum Microphones {
    Closed,
    /// The system asks the person.
    Asking(Receiver<Option<Why>>),
    Open { engine: Retained<AVAudioEngine>, came: Arc<Mutex<Sound>> },
}

impl PlainMicrophone {
    pub fn new() -> PlainMicrophone {
        PlainMicrophone(Microphones::Closed)
    }

    fn begin(&mut self) -> Result<(), Why> {
        let came = Arc::new(Mutex::new(Sound::default()));
        self.0 = Microphones::Open { engine: into(&came)?, came };
        Ok(())
    }
}

/// An engine whose sound is gathered in `came`.
fn into(came: &Arc<Mutex<Sound>>) -> Result<Retained<AVAudioEngine>, Why> {
    let came = came.clone();
    opened(move |buffer| {
        let mut came = came.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: a plain reading of the buffer's form.
        came.rate = unsafe { buffer.format().sampleRate() } as usize;
        came.samples.extend_from_slice(samples(buffer).0);
    })
}

impl Microphone for PlainMicrophone {
    fn can(&self) -> Can {
        allowed::microphone()
    }

    fn open(&mut self) -> Result<(), Why> {
        self.close();
        match self.can() {
            Can::NotHere(why) => Err(why),
            Can::Ready => self.begin(),
            Can::WillAsk => {
                self.0 = Microphones::Asking(allowed::ask_for_microphone());
                Ok(())
            }
        }
    }

    fn sound(&mut self) -> Result<Sound, Why> {
        if let Microphones::Asking(answer) = &self.0 {
            match answer.try_recv() {
                Err(TryRecvError::Empty) => return Ok(Sound::default()),
                Ok(None) => self.begin()?,
                Ok(Some(why)) => return Err(why),
                Err(TryRecvError::Disconnected) => return Err(Why::MicrophoneOff),
            }
        }
        let Microphones::Open { engine, came } = &mut self.0 else { return Ok(Sound::default()) };
        // Another microphone was plugged in, or this one taken out: the engine stops by itself.
        // SAFETY: only asks whether it runs.
        if !unsafe { engine.isRunning() } {
            closed(engine);
            *engine = into(came)?;
        }
        let mut came = came.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Sound { samples: std::mem::take(&mut came.samples), rate: came.rate })
    }

    fn close(&mut self) {
        if let Microphones::Open { engine, .. } = &self.0 {
            closed(engine);
        }
        self.0 = Microphones::Closed;
    }
}

impl Drop for PlainMicrophone {
    fn drop(&mut self) {
        self.close();
    }
}

/// This Mac's loudspeaker. An engine runs only while something is played, so nothing stays awake after it.
pub struct PlainLoudspeaker {
    plays: RefCell<Option<Playing>>,
    /// 0 to 1; a test is silent.
    volume: f32,
}

struct Playing {
    engine: Retained<AVAudioEngine>,
    player: Retained<AVAudioPlayerNode>,
    /// The samples a second of all it plays.
    rate: usize,
    /// Pieces that are not played to their end.
    waits: Arc<AtomicUsize>,
}

impl Drop for Playing {
    fn drop(&mut self) {
        // SAFETY: to stop what is stopped does nothing.
        unsafe {
            self.player.stop();
            self.engine.stop();
        }
    }
}

impl PlainLoudspeaker {
    pub fn new() -> PlainLoudspeaker {
        PlainLoudspeaker { plays: RefCell::new(None), volume: 1. }
    }
}

impl Loudspeaker for PlainLoudspeaker {
    fn can(&self) -> Can {
        Can::Ready
    }

    fn play(&mut self, sound: &Sound) -> Result<(), Why> {
        self.stop();
        if sound.samples.is_empty() {
            return Ok(());
        }
        self.plays = RefCell::new(Some(playing(sound, self.volume)?));
        Ok(())
    }

    fn add(&mut self, sound: &Sound) -> Result<(), Why> {
        if sound.samples.is_empty() {
            return Ok(());
        }
        let plays = self.is_playing();
        match self.plays.get_mut() {
            Some(playing) if plays && playing.rate == sound.rate => schedule(playing, sound),
            _ => self.play(sound),
        }
    }

    fn is_playing(&self) -> bool {
        let mut plays = self.plays.borrow_mut();
        // (The engine stops by itself when the loudspeaker it played on is gone.)
        // SAFETY: only asks whether it runs.
        let goes_on = plays.as_ref().is_some_and(|playing| playing.waits.load(Ordering::Acquire) > 0 && unsafe { playing.engine.isRunning() });
        if !goes_on {
            *plays = None;
        }
        goes_on
    }

    fn stop(&mut self) {
        self.plays = RefCell::new(None);
    }
}

fn cannot() -> Why {
    Why::Failed("the loudspeaker does not take this sound".into())
}

fn form(rate: usize) -> Result<Retained<AVAudioFormat>, Why> {
    // SAFETY: one channel of floats, a form that Apple's code knows.
    unsafe { AVAudioFormat::initStandardFormatWithSampleRate_channels(AVAudioFormat::alloc(), rate as f64, 1) }.ok_or_else(cannot)
}

/// Have the player play this after all it has.
fn schedule(playing: &Playing, sound: &Sound) -> Result<(), Why> {
    let long = u32::try_from(sound.samples.len()).map_err(|_| cannot())?;
    let form = form(sound.rate)?;
    // SAFETY: the buffer is of the form it is made with, one channel of floats as long as the sound, and the
    // player was connected with that form.
    unsafe {
        let buffer = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(AVAudioPCMBuffer::alloc(), &form, long).ok_or_else(cannot)?;
        let channels = buffer.floatChannelData();
        if channels.is_null() {
            return Err(cannot());
        }
        std::ptr::copy_nonoverlapping(sound.samples.as_ptr(), (*channels).as_ptr(), sound.samples.len());
        buffer.setFrameLength(long);
        let waits = playing.waits.clone();
        waits.fetch_add(1, Ordering::AcqRel);
        let done = RcBlock::new(move |_: AVAudioPlayerNodeCompletionCallbackType| {
            waits.fetch_sub(1, Ordering::AcqRel);
        });
        playing.player.scheduleBuffer_completionCallbackType_completionHandler(&buffer, AVAudioPlayerNodeCompletionCallbackType::DataPlayedBack, RcBlock::as_ptr(&done));
    }
    Ok(())
}

fn playing(sound: &Sound, volume: f32) -> Result<Playing, Why> {
    let failed = |error: Retained<NSError>| Why::Failed(error.localizedDescription().to_string());
    let form = form(sound.rate)?;
    // SAFETY: the player is attached and connected before it is started, and only where there is a loudspeaker and
    // the engine runs: Apple's code ends the program otherwise.
    unsafe {
        let (engine, player) = (AVAudioEngine::new(), AVAudioPlayerNode::new());
        if engine.outputNode().outputFormatForBus(0).sampleRate() <= 0. {
            return Err(Why::Failed("there is no loudspeaker".into()));
        }
        engine.attachNode(&player);
        let mixer = engine.mainMixerNode();
        engine.connect_to_format(&player, &mixer, Some(&form));
        mixer.setOutputVolume(volume);
        engine.prepare();
        engine.startAndReturnError().map_err(failed)?;
        let playing = Playing { engine, player, rate: sound.rate, waits: Arc::default() };
        schedule(&playing, sound)?;
        playing.player.play();
        Ok(playing)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn a_program_that_is_no_app_gets_no_microphone_and_asks_nobody() {
        let mut microphone = PlainMicrophone::new();
        assert_eq!(microphone.can(), Can::NotHere(Why::NotAnApp));
        assert_eq!(microphone.open(), Err(Why::NotAnApp));
        assert_eq!(microphone.sound(), Ok(Sound::default()));
    }

    /// (Silent: its volume is 0. A machine with no loudspeaker says so, and that is all.)
    #[test]
    fn a_sound_lasts_as_long_as_it_is_and_stop_ends_it_at_once() {
        let mut speaker = PlainLoudspeaker { volume: 0., ..PlainLoudspeaker::new() };
        let sound = Sound { samples: vec![0.1; 12_000], rate: 24_000 };
        if let Err(why) = speaker.play(&sound) {
            return assert_eq!(why, Why::Failed("there is no loudspeaker".into()));
        }
        let began = Instant::now();
        while speaker.is_playing() && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let lasted = began.elapsed().as_secs_f32();
        assert!((0.4..2.).contains(&lasted), "half a second of sound took {lasted} s");
        assert!(speaker.plays.borrow().is_none(), "the engine went with it");
        // In two pieces it lasts as long as both.
        speaker.add(&sound).unwrap();
        speaker.add(&sound).unwrap();
        let began = Instant::now();
        while speaker.is_playing() && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let lasted = began.elapsed().as_secs_f32();
        assert!((0.9..3.).contains(&lasted), "a second of sound in two pieces took {lasted} s");
        speaker.play(&sound).unwrap();
        speaker.stop();
        assert!(!speaker.is_playing());
    }
}
