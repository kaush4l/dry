//! The sealed instance: the engine compiled to one `.wasm` file that
//! imports nothing. A file with no imports cannot reach a disk, a network
//! or a clock; it can only be handed bytes and hand bytes back. The same
//! file runs on a Mac, through a wasm interpreter, and in a browser.
//!
//! Built with `cargo build -p dry-instance --target wasm32-unknown-unknown --release`;
//! the file is `target/wasm32-unknown-unknown/release/dry_instance.wasm`.
//!
//! Its memory is one array of bytes that the host can also read and write
//! (wasm calls it "linear memory"; a pointer is an index into it). So bytes
//! cross the seal like this, one step at a time:
//!
//! ```text
//!   host                                        instance
//!   ptr = give(len)                       ───►  makes room for len bytes
//!   writes the Asked JSON at ptr
//!   packed = step(ptr, len)               ───►  reads it, frees it, runs one step,
//!                                               puts the Told JSON somewhere new
//!   answer_ptr = packed >> 32
//!   answer_len = packed & 0xFFFF_FFFF
//!   reads the Told JSON at answer_ptr
//!   take_back(answer_ptr, answer_len)     ───►  frees the answer
//! ```
//!
//! `step` frees the input itself, so the host frees only answers. What the
//! bytes mean (`Asked` in, `Told` out) is in `dry_core::engine::sealed`.
//!
//! The packing needs a place that fits in 32 bits, as it does on wasm. On
//! a 64-bit machine `pack` would lose the top half of a place, so the
//! tests here call `answer`, the part of `step` before the packing.
//!
//! These three functions are the only exports besides the memory. Nothing
//! here can fail on any input: bytes that are not an `Asked` give a `Told`
//! with a problem. Should the instance still go wrong (memory runs out),
//! wasm stops it with a trap the host sees; that needs no import either.

use dry_core::engine::step_bytes;

/// Make room for `len` bytes in the instance's memory, and say where.
/// The host writes its input there, then calls `step` with the same place.
// (`#[unsafe(no_mangle)]` keeps the name `give` in the built file, so the
// host can find it; `extern "C"` makes it callable from outside Rust.
// `*mut u8` is a raw place in memory, here an index into the instance's
// bytes, which Rust does not check.)
#[unsafe(no_mangle)]
pub extern "C" fn give(len: usize) -> *mut u8 {
    hand_out(vec![0; len])
}

/// Run one step on the `len` bytes at `ptr`, which `give` made. Returns
/// where the answer is, packed in one number: its place in the top 32 bits,
/// its length in the bottom 32. (A wasm function returns one value, and on
/// wasm a place is 32 bits, so both fit.) The input is freed here.
///
/// # Safety
///
/// `ptr` and `len` must be exactly what one call to `give` made and
/// returned, not yet passed to `step` or `take_back`.
// (`unsafe fn`: the compiler cannot check the promise above; the caller
// must keep it. `unsafe { .. }` inside marks the line that relies on it.)
#[unsafe(no_mangle)]
pub unsafe extern "C" fn step(ptr: *mut u8, len: usize) -> u64 {
    // SAFETY: the caller promises `ptr` and `len` came from `give`, so
    // they are one block of bytes this instance made and still owns.
    let (answer, answer_len) = unsafe { answer(ptr, len) };
    pack(answer, answer_len)
}

/// The host is done with an answer `step` gave: free it.
///
/// # Safety
///
/// `ptr` and `len` must be exactly an answer's place and length, as `step`
/// packed them, given back once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn take_back(ptr: *mut u8, len: usize) {
    // SAFETY: the caller promises this is a block `hand_out` made, so
    // taking it back frees it the way it was made.
    drop(unsafe { taken_back(ptr, len) });
}

/// Run one step and leave its answer in memory: the answer's place and
/// length. The part of `step` that is the same on any machine; only the
/// packing into one number needs 32-bit places, so the tests use this.
///
/// # Safety
///
/// As for `step`.
unsafe fn answer(ptr: *mut u8, len: usize) -> (*mut u8, usize) {
    // SAFETY: as promised to `step`, this is a block `give` made.
    let input = unsafe { taken_back(ptr, len) };
    let told = step_bytes(&input);
    let told_len = told.len();
    (hand_out(told), told_len)
}

/// Give a block of bytes to the host: from here on only its place is kept,
/// and the block lives until `taken_back` is called with the same place
/// and length. (Java has no such thing; Rust would otherwise free the
/// block when the function ends.)
fn hand_out(bytes: Vec<u8>) -> *mut u8 {
    // (`into_boxed_slice` drops spare room, so the length alone is enough
    // to free the block later.)
    // (`into_raw` lets go of the block without freeing it; `cast::<u8>()`
    // gives the place of its first byte, which is all the host is told.)
    Box::into_raw(bytes.into_boxed_slice()).cast::<u8>()
}

/// Take back a block `hand_out` gave, as an owned value again: it is freed
/// when that value is dropped.
///
/// # Safety
///
/// `ptr` and `len` must be a place and length `hand_out` returned, taken
/// back only once.
unsafe fn taken_back(ptr: *mut u8, len: usize) -> Box<[u8]> {
    let block = std::ptr::slice_from_raw_parts_mut(ptr, len);
    // SAFETY: the caller promises this block came from `hand_out`, so it
    // was made as a boxed slice of exactly this length.
    unsafe { Box::from_raw(block) }
}

/// An answer's place and length in one number, place in the top half.
// (A place cannot widen to `u64` directly: it becomes a whole number
// (`usize`) first, and that number widens.)
fn pack(ptr: *mut u8, len: usize) -> u64 {
    ((ptr as usize as u64) << 32) | (len as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::{Agent, Asked, Endpoint, Engine, Heard, Run, Told, Toolbox, Want};

    fn asked() -> Asked {
        let engine = Engine::read("helper", "Helps with files.\n\n## tools\n- read\n\n## instructions\nYou are the helper.\n").unwrap();
        let endpoint = Endpoint {
            name: "local".into(),
            about: "Here.".into(),
            api: "chat".into(),
            address: "http://127.0.0.1:1/v1".into(),
            model: "small".into(),
            key_from: None,
            limit: 256,
            limit_key: None,
            holds: None,
            command: None,
        };
        let agent = Agent::new(engine, &Toolbox::of_files().cards(), endpoint).unwrap();
        Asked { agent, run: Run::new("helper"), heard: Some(Heard::Said("What is in notes.txt?".into())) }
    }

    /// What a host does: give, write, step, read, take back.
    fn round_trip(input: &[u8]) -> Vec<u8> {
        let place = give(input.len());
        // SAFETY: `give` made exactly `input.len()` bytes at `place`.
        unsafe { std::ptr::copy_nonoverlapping(input.as_ptr(), place, input.len()) };
        // SAFETY: `place` and its length are what `give` returned.
        let (answer_place, answer_len) = unsafe { answer(place, input.len()) };
        // SAFETY: `answer` made this block, so it can be read; it is copied out first.
        let told = unsafe { std::slice::from_raw_parts(answer_place, answer_len) }.to_vec();
        // SAFETY: the same block, given back once, after the copy.
        unsafe { take_back(answer_place, answer_len) };
        told
    }

    #[test]
    fn an_asked_handed_in_comes_back_as_a_told_that_waits_for_the_model() {
        let told: Told = serde_json::from_slice(&round_trip(&serde_json::to_vec(&asked()).unwrap())).unwrap();
        assert_eq!(told.problem, None);
        let Want::Model(request) = told.want else { panic!("{:?}", told.want) };
        assert_eq!(request.body["messages"][1]["content"], "What is in notes.txt?");
    }

    #[test]
    fn nothing_handed_in_still_gets_an_answer() {
        let told: Told = serde_json::from_slice(&round_trip(b"")).unwrap();
        assert!(told.problem.is_some());
    }

    #[test]
    fn a_place_and_a_length_pack_into_one_number() {
        let packed = pack(0x0001_2340 as *mut u8, 77);
        assert_eq!(packed >> 32, 0x0001_2340);
        assert_eq!(packed & 0xFFFF_FFFF, 77);
    }
}
