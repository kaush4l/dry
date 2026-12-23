//! Sealed, in a page: the browser itself runs the sealed instance file the
//! app carries (`instances::sealed::CARRIED`), the same file an interpreter
//! runs on the desktop (`crates/agent/src/sealed.rs`, its counterpart). It is given nothing to import (an empty
//! object), so inside the page it can reach nothing either: no storage, no
//! network, no page. It can only be handed bytes and hand bytes back.
//!
//! One step crosses the seal exactly as on the desktop (the calling rules
//! are in `crates/instance/src/lib.rs`):
//!
//! ```text
//!   this page                                      the instance
//!   place = give(len)                       ───►   makes room for the step
//!   writes the Asked JSON at place
//!   packed = step(place, len)               ───►   frees the step, runs it,
//!                                                  leaves the Told JSON somewhere
//!   reads the Told JSON at packed's place
//!   take_back(answer place, answer len)     ───►   frees the answer
//! ```
//!
//! The file is compiled and a fresh instance made for every step, at once
//! (not with the browser's waiting `instantiate`): `instances` asks for a
//! step in the middle of its own work, which cannot wait. Measured in
//! Chrome: compiling the file takes about 0.3 ms, making an instance 0.1 ms,
//! and a step about 2 ms. Nothing is kept between two steps, as on the
//! desktop, so nothing is lost when one goes wrong.
//!
//! What the desktop has and a page does not: a budget per step. A page
//! cannot stop code it is running; only a Web Worker can be stopped from
//! outside. The file is the app's own and answers every step, so a step that
//! never ends would be a bug in it; the Worker is the next move if one is
//! ever needed.
//!
//! (Java: the desktop's `Sealed` implements the `Stepper` interface of the
//! terminal program's crate. That crate cannot be built for a browser, so
//! this `Sealed` has the same method without the interface. Its `step`
//! takes `&self`: the instance's memory changes, but this value does not.)

use dry_core::engine::{Asked, Seen, Told, asked_bytes};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::js_sys::{Function, Object, Reflect, Uint8Array, WebAssembly};

use super::said;
use crate::instances::sealed::CARRIED;

/// One step, decided by the carried file, run by the browser.
// (The app's own steps go through `step_seeing`; the tests below ask this.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn step(asked: Asked) -> Result<Told, String> {
    step_seeing(asked, &Seen::default())
}

/// As `step`, with the instance's artifacts as they are now: a request to
/// the model in the answer ends with them. With nothing seen it is `step`.
pub fn step_seeing(asked: Asked, seen: &Seen) -> Result<Told, String> {
    Sealed::open(CARRIED)?.step_seeing(asked, seen)
}

/// One instance of the sealed file, made by the browser: its memory and its
/// three functions.
pub struct Sealed {
    memory: WebAssembly::Memory,
    give: Function,
    step: Function,
    take_back: Function,
}

impl Sealed {
    /// Compile the file and make an instance of it with nothing to import.
    /// Refused, with the reason, when the file asks for anything.
    pub fn open(bytes: &[u8]) -> Result<Sealed, String> {
        let module = WebAssembly::Module::new(&Uint8Array::from(bytes)).map_err(|problem| said("the browser could not compile the instance file", &problem))?;
        // The seal, checked here too: a sealed instance imports nothing.
        let asks = WebAssembly::Module::imports(&module).length();
        if asks > 0 {
            return Err(format!("This instance file asks for {asks} things from its host; a sealed instance asks for nothing."));
        }
        let nothing = Object::new();
        let made = WebAssembly::Instance::new(&module, &nothing).map_err(|problem| said("the browser could not make an instance", &problem))?;
        let exports = made.exports();
        Ok(Sealed {
            memory: export(&exports, "memory")?,
            give: export(&exports, "give")?,
            step: export(&exports, "step")?,
            take_back: export(&exports, "take_back")?,
        })
    }

    /// One step: give, write, step, read, take back. A refusal of what was
    /// heard is a `Told` with its `problem`; `Err` is a step that could not
    /// be run at all, as on the desktop. What is seen crosses beside the
    /// step; with nothing seen the bytes are the `Asked` alone, as always.
    pub fn step_seeing(&self, asked: Asked, seen: &Seen) -> Result<Told, String> {
        let input = asked_bytes(&asked, seen)?;
        let Ok(len) = u32::try_from(input.len()) else {
            return Err(format!("The step is too large to hand to the instance: {} bytes.", input.len()));
        };
        let place = self.call("give", &self.give, &[len.into()])?;
        // (`as u32`: the page hands every number as a decimal; a place is a
        // whole number below 4 GB, so cutting the fraction changes nothing.)
        let place = place.as_f64().ok_or("The instance's `give` gave no place.")? as u32;
        self.bytes(place, len)?.copy_from(&input);
        let packed = self.call("step", &self.step, &[place.into(), len.into()])?;
        // (`i64::try_from`: wasm hands a 64-bit number to the page as a
        // BigInt; this reads it back. The place is in the top 32 bits.)
        let packed = i64::try_from(packed).map_err(|_| "The instance's `step` gave no answer's place.".to_string())? as u64;
        let (answer_place, answer_len) = ((packed >> 32) as u32, packed as u32);
        let answer = self.bytes(answer_place, answer_len)?.to_vec();
        self.call("take_back", &self.take_back, &[answer_place.into(), answer_len.into()])?;
        serde_json::from_slice(&answer).map_err(|problem| format!("The instance's answer is not a step's answer: {problem}."))
    }

    /// A view of `len` bytes at `place` in the instance's memory, checked
    /// against the memory's size, so a wrong place is a sentence.
    fn bytes(&self, place: u32, len: u32) -> Result<Uint8Array, String> {
        let buffer = self.memory.buffer();
        let size = Uint8Array::new(&buffer).length();
        let inside = place.checked_add(len).is_some_and(|end| end <= size);
        if !inside {
            return Err("The instance answered at a place outside its memory.".to_string());
        }
        Ok(Uint8Array::new_with_byte_offset_and_length(&buffer, place, len))
    }

    /// Call one of the instance's functions with these numbers.
    fn call(&self, name: &str, function: &Function, numbers: &[JsValue]) -> Result<JsValue, String> {
        let arguments: wasm_bindgen_futures::js_sys::Array = numbers.iter().collect();
        function.apply(&JsValue::UNDEFINED, &arguments).map_err(|problem| said(&format!("The instance broke in `{name}`"), &problem))
    }
}

/// One of the instance's exports, of the kind expected.
// (`T: JsCast`: any browser type a value can be checked to be, here a
// `Function` or a `Memory`. `JsValue` is any value of the page's;
// `Reflect::get` reads one of an object's fields by name, and `dyn_into`
// checks the value is a `T`, giving it back as one.)
fn export<T: JsCast>(exports: &Object, name: &str) -> Result<T, String> {
    let found = Reflect::get(exports, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED);
    found.dyn_into::<T>().map_err(|_| format!("This instance file has no `{name}` of the shape an instance has."))
}

// Tests in a real browser (headless Chrome, `cargo test-browser`).
#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::{Agent, Endpoint, Engine, Heard, Run, Toolbox, Want};
    use wasm_bindgen_test::wasm_bindgen_test;

    fn asked(heard: Option<Heard>) -> Asked {
        let engine = Engine::read("helper", "Helps with files.\n\n## tools\n- read\n- terminal\n\n## instructions\nYou are the helper.\n").unwrap();
        let endpoint = Endpoint::read("local", "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        let agent = Agent::new(engine, &Toolbox::of_files().cards(), endpoint).unwrap();
        Asked { agent, run: Run::new("helper"), heard }
    }

    #[wasm_bindgen_test]
    fn the_browser_runs_the_carried_file_with_nothing_to_import_and_it_asks_the_model() {
        let told = step(asked(Some(Heard::Said("Write hello.txt".into())))).unwrap();
        assert_eq!(told.problem, None);
        let Want::Model(request) = told.want else { panic!("{:?}", told.want) };
        assert_eq!(request.body["messages"][1]["content"], "Write hello.txt");
    }

    #[wasm_bindgen_test]
    fn the_browser_and_the_engine_give_the_same_told() {
        let heard = Some(Heard::Said("Write hello.txt".into()));
        assert_eq!(step(asked(heard.clone())), Ok(dry_core::engine::step(asked(heard))));
        assert_eq!(step(asked(Some(Heard::Allowed(true)))), Ok(dry_core::engine::step(asked(Some(Heard::Allowed(true))))));
    }

    #[wasm_bindgen_test]
    fn what_is_seen_crosses_the_seal_beside_the_step_and_ends_the_request() {
        use dry_core::engine::Artifact;
        let seen = Seen { artifacts: vec![Artifact { name: "plan".into(), kind: None, about: String::new(), body: "1. read".into() }] };
        let heard = Some(Heard::Said("Write hello.txt".into()));
        let told = step_seeing(asked(heard.clone()), &seen).unwrap();
        assert_eq!(told, dry_core::engine::step_seeing(asked(heard.clone()), &seen));
        let Want::Model(request) = &told.want else { panic!("{:?}", told.want) };
        assert_eq!(request.body["messages"][1]["content"], "Write hello.txt\n\nYour artifacts now:\n\n### plan (7 characters)\n\n1. read");
        // The run handed back holds none of it.
        assert_eq!(told.run, step(asked(heard)).unwrap().run);
    }

    #[wasm_bindgen_test]
    fn bytes_that_are_not_wasm_are_refused_with_a_sentence() {
        let Err(problem) = Sealed::open(b"not a wasm file") else { panic!("opened") };
        assert!(problem.starts_with("the browser could not compile the instance file: "), "{problem}");
    }
}
