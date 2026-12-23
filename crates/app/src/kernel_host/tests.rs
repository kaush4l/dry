//! A page for the tests: it runs nothing, and keeps what it was told. A
//! test then says what a real page would say back (`sessions::heard`), so
//! the host's side is tried with no web view, on any thread.
//!
//! ```text
//!   the code under test ── tell(call) ──► Scripted: the calls, in order
//!   the test ── reads them (`of`, `typed`, `opening`, `asked`), and answers as the page would
//! ```
//!
//! The real page is tried by `dry --check-kernel` (`check.rs`), which
//! needs the main thread and a few seconds.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::Page;
use super::calls::Call;

/// A page that only keeps what it was told.
#[derive(Default)]
pub struct Scripted {
    calls: Mutex<Vec<Call>>,
    /// Why no machine can be made in it, when a test says so.
    refusal: Mutex<Option<String>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Page for Scripted {
    fn ready(&self) -> Result<(), String> {
        held(&self.refusal).clone().map_or(Ok(()), Err)
    }

    fn tell(&self, call: Call) {
        held(&self.calls).push(call);
    }
}

impl Scripted {
    /// A new one, twice: as the page the code is given, and as itself for
    /// the test to read.
    pub fn new() -> (Arc<dyn Page>, Arc<Scripted>) {
        let scripted = Arc::new(Scripted::default());
        let page: Arc<dyn Page> = scripted.clone();
        (page, scripted)
    }

    /// From now on no machine can be made here, and why.
    pub fn refuse(&self, why: &str) {
        *held(&self.refusal) = Some(why.to_string());
    }

    /// A machine can be made here again.
    pub fn allow(&self) {
        *held(&self.refusal) = None;
    }

    /// Everything it was told, in order.
    pub fn calls(&self) -> Vec<Call> {
        held(&self.calls).clone()
    }

    /// What it was told of the terminal `id`, in order.
    pub fn of(&self, id: &str) -> Vec<Call> {
        let about = |call: &Call| match call {
            Call::Open { id, .. } | Call::Type { id, .. } | Call::Resize { id, .. } | Call::Stop { id } => Some(id.clone()),
            Call::Ask { .. } | Call::Net(_) | Call::Rest => None,
        };
        self.calls().into_iter().filter(|call| about(call).as_deref() == Some(id)).collect()
    }

    /// The number of the last open of `id`.
    pub fn opening(&self, id: &str) -> u64 {
        let opened = self.of(id).into_iter().rev().find_map(|call| if let Call::Open { opening, .. } = call { Some(opening) } else { None });
        opened.unwrap_or_else(|| panic!("{id} was never opened"))
    }

    /// Everything typed to the shell of `id`, in order.
    pub fn typed(&self, id: &str) -> Vec<u8> {
        self.of(id).into_iter().filter_map(|call| if let Call::Type { bytes, .. } = call { Some(bytes) } else { None }).flatten().collect()
    }

    /// The number of the last ask for `what`.
    pub fn asked(&self, what: &str) -> u64 {
        let asked = self.calls().into_iter().rev().find_map(|call| match call {
            Call::Ask { asked, what: named, .. } if named == what => Some(asked),
            _ => None,
        });
        asked.unwrap_or_else(|| panic!("{what} was never asked for"))
    }
}
