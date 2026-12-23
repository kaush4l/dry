//! A folder of its own for one test, under the system's temporary folder,
//! removed again when the test ends.

use std::fs;
use std::path::PathBuf;

/// A test's own folder: `<temp>/dry-agent-<process id>-<test's name>`.
/// The process id keeps two test runs apart; the name keeps two tests apart.
pub struct Scratch {
    pub path: PathBuf,
}

impl Scratch {
    /// A new, empty folder for the test named.
    pub fn new(test: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("dry-agent-{}-{test}", std::process::id()));
        // A folder left by a test that crashed earlier is cleared first.
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Scratch { path }
    }
}

impl Drop for Scratch {
    /// (Java: like `close()` in try-with-resources, run when the test's
    /// `Scratch` goes out of scope, even when the test fails.)
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
