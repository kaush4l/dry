//! Kernels: the Linux machines a browser page runs, as the page shows
//! them. Each embedded session has one, and so has each instance once it
//! ran a command (`web/kernel.rs`); the page's JavaScript holds them all,
//! by id, and says what each uses.
//!
//! ```text
//!   dryKernel.kernels()            (unkernel/tools.js)
//!     [{"id":"shell-1","usedMiB":41,"limitMiB":2048,"diskMiB":52,"network":true}, …]
//!          │ read
//!          ▼
//!   Kernel { id, used, limit, … } ──► memory  ──► "41 MB in use, of at most 2048 MB"
//!                                 ──► disk    ──► "52 MB kept on its disk"
//!                                 ──► network ──► "May fetch from the hosts on your list: 16.3 MB fetched; refused: example.com (1)"
//! ```
//!
//! Plain data and words only: nothing here calls the page, so it is tried
//! on a computer. `web/kernels.rs` asks the page, every few seconds while
//! the server page is shown.
//!
//! What the numbers are. `used` is the memory the machine's own Linux
//! counts as in use (its `/proc/meminfo`: all of it, less what is
//! available). `limit` is the memory the machine was given when it
//! started, which it can never pass; the page pays only for what the
//! machine has touched, so `used` is the cost and `limit` the most it
//! could become. `disk` is what the machine's own disk keeps: the blocks
//! written to it, which are there at its next start. `network` is whether
//! it was booted with a network; what it then fetched, and what it was
//! refused, is counted by the Mac app, which carries it (`reach`: a page
//! says none, since a machine in a page has no network).

use dry_core::ui::{Language, word};
use serde::Deserialize;

/// One Linux machine the page runs.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Kernel {
    /// Whose it is: a session's id, or an instance's.
    pub id: String,
    /// The memory in use inside it, in MiB. `None`: it could not be asked
    /// (it is starting, or busy).
    #[serde(rename = "usedMiB", default)]
    pub used: Option<u64>,
    /// The most memory it can ever use, in MiB.
    #[serde(rename = "limitMiB", default)]
    pub limit: Option<u64>,
    /// What its disk keeps, in MiB. `None`: it has no disk, or one that
    /// could not be kept, so its changes are in its memory only.
    #[serde(rename = "diskMiB", default)]
    pub disk: Option<u64>,
    /// Whether it was booted with a network.
    #[serde(default)]
    pub network: bool,
    /// What it fetched and was refused, as the app that carries its
    /// network counted it. Never said by the page.
    #[serde(skip)]
    pub reach: Option<Reach>,
}

/// What a machine did with its network, counted by the app that carries it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reach {
    /// Bytes it fetched, and bytes it sent.
    pub down: u64,
    pub up: u64,
    /// Each name or address it was refused, and how many times.
    pub refused: Vec<(String, u64)>,
}

/// The kernels the page's JavaScript listed, from its JSON text.
// (Called only in a browser page, and compiled everywhere so its test
// runs on a computer.)
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn read(json: &str) -> Result<Vec<Kernel>, String> {
    serde_json::from_str(json).map_err(|problem| format!("the list of Linux machines could not be read: {problem}"))
}

/// What a kernel uses, in words.
pub fn memory(kernel: &Kernel, language: &Language) -> String {
    let said = match (kernel.used, kernel.limit) {
        (Some(_), Some(_)) => word::SESSIONS_MEMORY,
        (Some(_), None) => word::SESSIONS_MEMORY_USED,
        (None, Some(_)) => word::SESSIONS_MEMORY_LIMIT,
        (None, None) => word::SESSIONS_MEMORY_UNKNOWN,
    };
    let number = |known: Option<u64>| known.map(|known| known.to_string()).unwrap_or_default();
    language.fill(said, &[("used", &number(kernel.used)), ("limit", &number(kernel.limit))])
}

/// What a kernel's disk keeps, in words: nothing for one with no disk.
pub fn disk(kernel: &Kernel, language: &Language) -> String {
    kernel.disk.map(|kept| language.fill(word::SESSIONS_DISK, &[("kept", &kept.to_string())])).unwrap_or_default()
}

/// What a kernel may reach, in words, with what it fetched and what it
/// was refused when that is known.
pub fn network(kernel: &Kernel, language: &Language) -> String {
    if !kernel.network {
        return language.say(word::SESSIONS_NO_NETWORK).to_string();
    }
    let megabytes = |bytes: u64| format!("{:.1} MB", bytes as f64 / 1e6);
    let mut said = language.say(word::SESSIONS_MAY_FETCH).to_string();
    if let Some(reach) = &kernel.reach {
        if reach.down + reach.up > 0 {
            said += &format!(": {}", language.fill(word::SESSIONS_FETCHED, &[("down", &megabytes(reach.down)), ("up", &megabytes(reach.up))]));
        }
        if !reach.refused.is_empty() {
            let refused: Vec<String> = reach.refused.iter().map(|(name, times)| format!("{name} ({times})")).collect();
            said += &format!("; {}", language.fill(word::SESSIONS_REFUSED, &[("hosts", &refused.join(", "))]));
        }
    }
    said
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;

    #[test]
    fn what_the_page_lists_is_read_whole_or_in_part() {
        let listed = read(r#"[{"id":"shell-1","usedMiB":41,"limitMiB":2048},{"id":"helper-1","usedMiB":null,"limitMiB":512},{"id":"shell-3"}]"#).unwrap();
        assert_eq!(listed[0], Kernel { id: "shell-1".into(), used: Some(41), limit: Some(2048), ..Kernel::default() });
        assert_eq!(listed[1], Kernel { id: "helper-1".into(), used: None, limit: Some(512), ..Kernel::default() });
        assert_eq!(listed[2], Kernel { id: "shell-3".into(), ..Kernel::default() });
        assert_eq!(read("[]"), Ok(Vec::new()));
        assert!(read("not json").unwrap_err().starts_with("the list of Linux machines could not be read: "));
    }

    #[test]
    fn what_a_kernel_uses_is_said_with_what_is_known() {
        let kernel = |used, limit| Kernel { id: "shell-1".into(), used, limit, ..Kernel::default() };
        assert_eq!(memory(&kernel(Some(41), Some(2048)), &LANGUAGES[0]), "41 MB in use, of at most 2048 MB");
        assert_eq!(memory(&kernel(Some(41), None), &LANGUAGES[0]), "41 MB in use");
        assert_eq!(memory(&kernel(None, Some(2048)), &LANGUAGES[0]), "At most 2048 MB; how much is in use is not known yet");
        assert_eq!(memory(&kernel(None, None), &LANGUAGES[0]), "How much it uses is not known yet");
    }

    #[test]
    fn a_kernels_disk_and_network_are_read_and_said_and_a_page_says_nothing_of_what_was_fetched() {
        let listed = read(r#"[{"id":"shell-1","usedMiB":30,"limitMiB":2048,"network":true,"disk":"dry-shell-1-18b2","diskMiB":52,"jit":true},{"id":"shell-2","diskMiB":null,"network":false}]"#).unwrap();
        assert_eq!(listed[0], Kernel { id: "shell-1".into(), used: Some(30), limit: Some(2048), disk: Some(52), network: true, reach: None });
        assert_eq!((disk(&listed[0], &LANGUAGES[0]), disk(&listed[1], &LANGUAGES[0])), ("52 MB kept on its disk".to_string(), String::new()));
        assert_eq!((network(&listed[0], &LANGUAGES[0]), network(&listed[1], &LANGUAGES[0])), ("May fetch from the hosts on your list".to_string(), "No network".to_string()));
        let mut fetched = listed[0].clone();
        fetched.reach = Some(Reach { down: 16_300_000, up: 12_000, refused: vec![("example.com".into(), 2), ("1.1.1.1".into(), 1)] });
        assert_eq!(network(&fetched, &LANGUAGES[0]), "May fetch from the hosts on your list: 16.3 MB fetched, 0.0 MB sent; refused: example.com (2), 1.1.1.1 (1)");
        fetched.reach = Some(Reach { down: 0, up: 0, refused: vec![("example.com".into(), 1)] });
        assert_eq!(network(&fetched, &LANGUAGES[0]), "May fetch from the hosts on your list; refused: example.com (1)");
        // What it was refused is never said of a machine whose network is off: it asks for nothing.
        fetched.network = false;
        assert_eq!(network(&fetched, &LANGUAGES[0]), "No network");
    }
}
