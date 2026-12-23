//! senses-mac: the channels on a Mac, each through Apple's own framework.
//!
//! A `Sense` here waits on the thread it is called from, which must not be the main one: Apple's
//! answers, and the panel, need the main thread free.

#![cfg(target_os = "macos")]

pub mod given;
pub mod media;
pub mod out;
pub mod picture;

use std::pin::pin;
use std::sync::mpsc::Receiver;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use channels::Sense;
use objc2_foundation::NSError;

/// How long one of Apple's answers may take when nobody is asked.
pub const SOON: Duration = Duration::from_secs(10);
/// How long a person has to answer the system's question.
pub const A_PERSON: Duration = Duration::from_secs(120);

/// Every channel that works in this program. `aloud` is false for a run that must be silent.
pub fn senses(aloud: bool, board: given::Board) -> Vec<Box<dyn Sense>> {
    vec![
        Box::new(picture::OwnWindow),
        Box::new(picture::Screen),
        Box::new(media::Camera),
        Box::new(media::Microphone),
        Box::new(given::Pick),
        Box::new(given::Paste(board)),
        Box::new(out::Copy(board)),
        Box::new(out::Notice),
        Box::new(out::Speech { aloud }),
    ]
}

/// What a channel gives, waited for here. Every one on a Mac is done by its first poll, as it waits
/// inside; polling again is only for one that is not.
pub fn wait<T>(soon: impl Future<Output = T>) -> T {
    let mut soon = pin!(soon);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(came) = soon.as_mut().poll(&mut context) {
            return came;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What one of Apple's callbacks sent, or a sentence when it never came.
pub fn answer<T>(from: &Receiver<Result<T, String>>, within: Duration, what: &str) -> Result<T, String> {
    from.recv_timeout(within).map_err(|_| format!("{what} gave no answer in {} seconds", within.as_secs()))?
}

/// An error of Apple's in words. None for no error.
///
/// # Safety
/// `problem` is null or a live NSError, as Apple's callbacks give it.
pub unsafe fn said(problem: *mut NSError) -> Option<String> {
    unsafe { problem.as_ref() }.map(|problem| problem.localizedDescription().to_string())
}
