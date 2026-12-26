//! The answers being written now, by instance. A model writes its answer
//! slowly; here is each one as far as it has come, so the person can read
//! along. It is only for showing: the run gets the answer once it is whole.
//!
//! ```text
//!   the job that asks the model ── keep(id, so far) ──► here ──► the window      (follow.rs, 10 times a second)
//!        (any thread)                                    │  └──► the server      (its stream, 4 times a second)
//!   the job came back ─────────── forget(id) ────────────┘  └──► Kept::open      (`Shown.growing`)
//! ```
//!
//! It is in memory only, never in the state: an answer cut off by a restart
//! is asked for again from the start, so there is nothing to keep. And it is
//! one place for the whole program, as a job's thread, the window's thread
//! and the server's thread all reach it without knowing of each other.
//!
//! (Java: a class with one static `Map`, and every method `synchronized`.)

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use dry_core::engine::wire::Growing;

/// The most bytes kept of an answer's words, and of its thought: the end of
/// it, which is what the person reads. The whole answer is in the run once
/// it is done. This bounds every place an answer in progress goes to.
const MOST_SHOWN: usize = 32 * 1024;

/// The most names kept of the tools an answer asks for.
const MOST_CALLS: usize = 32;

// (`static` with a `Mutex`: one value for the whole program, which one
// thread at a time may read or change.)
static ANSWERS: Mutex<BTreeMap<String, Growing>> = Mutex::new(BTreeMap::new());

/// The answers, through their lock.
fn answers() -> MutexGuard<'static, BTreeMap<String, Growing>> {
    // (A lock is "poisoned" when a thread stopped while holding it. Each
    // change here is one call that leaves the map whole, so it is used as it is.)
    ANSWERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The model of this instance has written so far.
pub fn keep(id: &str, so_far: &Growing) {
    let shown = Growing {
        words: the_end_of(&so_far.words),
        thought: the_end_of(&so_far.thought),
        calls: so_far.calls.iter().take(MOST_CALLS).cloned().collect(),
        waits: so_far.waits.clone(),
    };
    answers().insert(id.to_string(), shown);
}

/// The job came back, whatever came of it: there is no answer in progress.
pub fn forget(id: &str) {
    answers().remove(id);
}

/// The answer this instance's model is writing, if it is.
pub fn of(id: &str) -> Option<Growing> {
    answers().get(id).cloned()
}

/// Every answer being written, by its instance's id.
pub fn all() -> BTreeMap<String, Growing> {
    answers().clone()
}

/// The text, or its last `MOST_SHOWN` bytes after a `…`.
fn the_end_of(text: &str) -> String {
    if text.len() <= MOST_SHOWN {
        return text.to_string();
    }
    let mut start = text.len() - MOST_SHOWN;
    // (A letter may take several bytes: go on to where the next one begins.)
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &text[start..])
}

// The answers are shared by the whole program, and tests run side by side,
// so each test uses ids no other test has.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    fn words(words: &str) -> Growing {
        Growing { words: words.into(), ..Growing::default() }
    }

    #[test]
    fn an_answer_is_seen_from_another_thread_until_it_is_forgotten() {
        std::thread::spawn(|| keep("growing-1", &words("So far"))).join().unwrap();
        assert_eq!(of("growing-1"), Some(words("So far")));
        assert_eq!(all().get("growing-1"), Some(&words("So far")));
        forget("growing-1");
        assert_eq!(of("growing-1"), None);
    }

    #[test]
    fn only_the_end_of_a_very_long_answer_is_kept() {
        // Every letter takes two bytes, so the cut may fall inside one.
        keep("growing-2", &words(&format!("{}!", "é".repeat(MOST_SHOWN))));
        let shown = of("growing-2").unwrap().words;
        forget("growing-2");
        assert!(shown.starts_with("…é") && shown.ends_with("é!"));
        assert!(shown.len() <= MOST_SHOWN + "…".len());
    }
}
