//! Words said into sound that nobody hears, for `--check-senses`: whether the voices work here is
//! known only from one that speaks. It needs the program's first thread, where Apple's code calls
//! back, so a test of the crate cannot do it: `crates/app/tests/senses.rs` runs the program.

use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use dry_core::voice::{Say, Why};
use objc2_avf_audio::{AVAudioBuffer, AVAudioPCMBuffer, AVSpeechSynthesizer};
use objc2_foundation::{NSDate, NSRunLoop};

use super::speaker::utterance;

/// The voice says that it is done, but macOS 27 does not always: this long with no more sound is its end.
const SILENT: Duration = Duration::from_millis(700);
/// The first sound may take a while: a voice is loaded when it is first used.
const WITHIN: Duration = Duration::from_secs(15);

/// How long the words last when said.
pub fn lasts(what: &Say) -> Result<Duration, Why> {
    // The seconds until now, when the last part came, and whether it said that it is done.
    let came = Rc::new((Cell::new(0.), Cell::new(Instant::now()), Cell::new(false)));
    let kept = came.clone();
    let part = RcBlock::new(move |buffer: NonNull<AVAudioBuffer>| {
        // SAFETY: live inside this call.
        let seconds = unsafe { buffer.as_ref().downcast_ref::<AVAudioPCMBuffer>().map_or(0., |sound| f64::from(sound.frameLength()) / sound.format().sampleRate()) };
        kept.0.set(kept.0.get() + seconds);
        kept.1.set(Instant::now());
        kept.2.set(seconds == 0.);
    });
    // SAFETY: the block the method documents, called on this thread while its loop runs below; the
    // synthesizer is kept until then.
    let synthesizer = unsafe { AVSpeechSynthesizer::new() };
    let said = utterance(what)?;
    unsafe { synthesizer.writeUtterance_toBufferCallback(&said, RcBlock::as_ptr(&part)) };
    let began = Instant::now();
    loop {
        NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.02));
        let (seconds, last, is_done) = (came.0.get(), came.1.get(), came.2.get());
        if seconds > 0. && (is_done || last.elapsed() > SILENT) {
            return Ok(Duration::from_secs_f64(seconds));
        }
        if seconds == 0. && began.elapsed() > WITHIN {
            return Err(Why::Failed("the voice gave no sound".into()));
        }
    }
}
