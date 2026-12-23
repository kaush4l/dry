//! The ring: the last bytes a terminal's program wrote, and a count of all
//! it ever wrote. With the two, whoever follows a terminal from elsewhere
//! (another device, through the server) is only a number: the count it has
//! seen up to.
//!
//! ```text
//!   all the program wrote:   0 ............................ start ............ fed
//!                            (let go: only their count is known)   kept: 256 KB at most
//!
//!   since(seen)   start <= seen <= fed ──► the bytes from seen on, and the count after them
//!                 seen < start         ──► lost: they were let go; paint the screen again
//!                 seen > fed           ──► lost: that count is of another program
//! ```
//!
//! So a watcher that reads slowly costs the host nothing: nothing is kept
//! for it but these 256 KB, which every watcher shares. One that falls
//! further behind than that is told so, and is sent the screen as it is
//! (`Screen::repaint`) in place of the bytes it missed.
//!
//! Decides and keeps only: nothing here knows of a screen or a network.

use std::collections::VecDeque;

/// The most bytes kept of what a terminal's program wrote.
pub const RING: usize = 256 * 1024;

/// The last bytes fed, and the count of all fed.
// (`VecDeque`: a list that is cheap to add to at the end and to take from
// at the front, as a Java `ArrayDeque`.)
#[derive(Clone, Debug, Default)]
pub struct Ring {
    kept: VecDeque<u8>,
    /// How many bytes were ever fed: the count just past the last one kept.
    fed: u64,
}

/// What a watcher is given: the bytes since the count it had seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Since {
    /// The bytes from the count asked for on, as many as were asked for at most.
    pub bytes: Vec<u8>,
    /// The count just past the last byte given: what to ask from next. When
    /// `lost`, the count of all fed.
    pub at: u64,
    /// The count asked for is no longer kept: no bytes are given, and the
    /// watcher needs the screen painted again.
    pub lost: bool,
}

impl Ring {
    /// An empty ring whose count goes on from `fed`: for a terminal opened
    /// again under an id, so a count of the program before it reads as lost.
    pub fn going_on_from(fed: u64) -> Ring {
        Ring { kept: VecDeque::new(), fed }
    }

    /// The program wrote these bytes.
    pub fn push(&mut self, bytes: &[u8]) {
        self.fed += bytes.len() as u64;
        // More than the ring holds at once: only its end is kept.
        let bytes = &bytes[bytes.len().saturating_sub(RING)..];
        let over = (self.kept.len() + bytes.len()).saturating_sub(RING);
        // (`drain(..over)`: take that many away from the front, the oldest.)
        self.kept.drain(..over);
        self.kept.extend(bytes);
    }

    /// How many bytes were ever fed.
    pub fn fed(&self) -> u64 {
        self.fed
    }

    /// The bytes fed since the count `seen`, at most `most` of them.
    pub fn since(&self, seen: u64, most: usize) -> Since {
        let start = self.fed - self.kept.len() as u64;
        if seen < start || seen > self.fed {
            return Since { bytes: Vec::new(), at: self.fed, lost: true };
        }
        // (Both fit a `usize`: they are no more than the ring holds.)
        let from = (seen - start) as usize;
        let count = (self.kept.len() - from).min(most);
        let bytes: Vec<u8> = self.kept.range(from..from + count).copied().collect();
        Since { at: seen + count as u64, bytes, lost: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_watcher_who_keeps_up_gets_every_byte_once_and_in_order() {
        let mut ring = Ring::default();
        let mut seen = 0;
        let mut got = Vec::new();
        for piece in [&b"one "[..], b"two ", b"", b"three"] {
            ring.push(piece);
            let since = ring.since(seen, usize::MAX);
            assert!(!since.lost);
            got.extend(since.bytes);
            seen = since.at;
        }
        assert_eq!(got, b"one two three");
        assert_eq!((seen, ring.fed()), (13, 13));
        // Nothing new: nothing is given, and the count stays.
        assert_eq!(ring.since(seen, usize::MAX), Since { bytes: Vec::new(), at: 13, lost: false });
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn bytes_are_given_a_part_at_a_time_and_the_count_says_where_to_go_on() {
        let mut ring = Ring::default();
        ring.push(b"0123456789");
        let first = ring.since(0, 4);
        assert_eq!((first.bytes.as_slice(), first.at, first.lost), (&b"0123"[..], 4, false));
        let second = ring.since(first.at, 4);
        assert_eq!((second.bytes.as_slice(), second.at), (&b"4567"[..], 8));
        let last = ring.since(second.at, 4);
        assert_eq!((last.bytes.as_slice(), last.at), (&b"89"[..], 10));
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_watcher_who_falls_behind_the_ring_is_told_it_lost_bytes() {
        let mut ring = Ring::default();
        ring.push(b"seen");
        let seen = ring.since(0, usize::MAX).at;
        // Exactly as much as the ring holds: the watcher's count is its
        // oldest byte still kept, so nothing is lost yet.
        ring.push(&vec![b'a'; RING - 4]);
        ring.push(b"bbbb");
        let kept_up = ring.since(seen, usize::MAX);
        assert_eq!((kept_up.bytes.len(), kept_up.lost, kept_up.at), (RING, false, 4 + RING as u64));
        // One byte more, and the byte after its count is gone.
        ring.push(b"c");
        assert_eq!(ring.since(seen, usize::MAX), Since { bytes: Vec::new(), at: 5 + RING as u64, lost: true });
        // The ring never holds more than its size, whatever was fed at once.
        ring.push(&vec![b'd'; 3 * RING]);
        let all = ring.since(ring.fed() - RING as u64, usize::MAX);
        assert_eq!((all.bytes.len(), all.lost), (RING, false));
        assert!(ring.since(ring.fed() - RING as u64 - 1, usize::MAX).lost);
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_count_of_another_program_reads_as_lost() {
        // A terminal opened again goes on counting from where the one
        // before it stopped, with nothing kept.
        let mut again = Ring::going_on_from(100);
        assert!(again.since(40, usize::MAX).lost, "a count from the program before");
        assert_eq!(again.since(100, usize::MAX), Since { bytes: Vec::new(), at: 100, lost: false });
        again.push(b"new");
        assert_eq!(again.since(100, usize::MAX).bytes, b"new");
        // A count past all that was fed is nobody's.
        assert!(again.since(104, usize::MAX).lost);
    }
}
