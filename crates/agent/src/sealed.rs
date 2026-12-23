//! The sealed stepper: runs each step of the engine inside a sealed instance
//! file (the engine compiled to `.wasm`), with an interpreter, instead of
//! calling the engine directly.
//!
//! The file imports nothing, so it can reach no disk, network or clock: it
//! can only be handed bytes and hand bytes back. That is checked when the
//! file is opened: a file that asks its host for anything is refused. One
//! step crosses the seal like this (the calling rules are in
//! `crates/instance/src/lib.rs`):
//!
//! ```text
//!   this program                                   the instance
//!   place = give(len)                       ───►   makes room for the step
//!   writes the Asked JSON at place
//!   packed = step(place, len)               ───►   frees the step, runs it,
//!                                                  leaves the Told JSON somewhere
//!   reads the Told JSON at packed's place
//!   take_back(answer place, answer len)     ───►   frees the answer
//! ```
//!
//! Every way this can go wrong is a sentence, never a crash: a file that is
//! not wasm, a function the file lacks, a step that breaks inside the
//! instance (wasm calls it a "trap"), an answer placed outside the
//! instance's memory, an answer that is not a `Told`.
//!
//! A broken file must not hang this program, so each step has a budget of
//! work (see `BUDGET_PER_STEP`). It guards against a broken file only: it is
//! not a limit on a run, which may still take any number of steps. The
//! budget is filled again before every step.
//!
//! After a step that went wrong, the instance is thrown away and a fresh
//! one is made from the file for the next step. Nothing is lost by that:
//! the instance keeps nothing between two steps by design (everything it
//! knows arrives in `Asked`), and the host still holds the run as it was.
//!
//! (Java: `Sealed` implements the `Stepper` interface. Inside, it is like a
//! separate tiny virtual machine with no access to anything: `wasmi` is
//! the machine, the file is the program it runs.)

use crate::stepper::Stepper;
use dry_core::engine::{Asked, Seen, Told, asked_bytes};
use std::path::Path;

/// How much work one step may do before it is stopped, in the
/// interpreter's "fuel": about one unit for each wasm instruction it runs.
/// Measured: a step costs about 800 units for each byte of the `Asked`
/// (5 million for a run of 32 turns, 6 KB). So this budget lets a run grow
/// to about 12 MB, far past any model's window, and stops an instance that
/// loops after about 4 seconds (18 in a debug build).
///
/// So it is also the largest run a sealed instance can step: past about
/// 12 MB of run, every step uses up its budget and the run cannot go on
/// sealed: the person starts a new one. Shortening does not help here: it
/// makes what the model is sent shorter, but every turn stays in the run.
pub const BUDGET_PER_STEP: u64 = 10_000_000_000;

/// The engine, run by an interpreter inside a sealed instance file.
///
/// (Not plain data like the rest of the host: it holds a running
/// interpreter. What it knows that matters, the run, is in each `Asked`.)
pub struct Sealed {
    /// The file, read and checked once. Fresh instances are made from it.
    module: wasmi::Module,
    /// The fuel each step starts with.
    budget: u64,
    /// The instance now. `None` after a step went wrong: the next step
    /// makes a fresh one.
    instance: Option<Instance>,
}

/// One instance made from the file: its memory and its three functions,
/// and the interpreter's own state for it (the "store").
// (`TypedFunc<(u32, u32), u64>`: a wasm function taking two 32-bit numbers
// and giving one 64-bit number, checked to have that shape when found.)
struct Instance {
    store: wasmi::Store<()>,
    memory: wasmi::Memory,
    give: wasmi::TypedFunc<u32, u32>,
    step: wasmi::TypedFunc<(u32, u32), u64>,
    take_back: wasmi::TypedFunc<(u32, u32), ()>,
}

impl Sealed {
    /// Open the instance file, check it, and make its first instance. Each
    /// step gets `BUDGET_PER_STEP`.
    pub fn open(file: &Path) -> Result<Sealed, String> {
        let bytes = std::fs::read(file).map_err(|problem| format!("{}: cannot be read: {problem}.", file.display()))?;
        Sealed::from_bytes(&bytes, BUDGET_PER_STEP).map_err(|problem| format!("{}: {problem}", file.display()))
    }

    /// A sealed stepper from the bytes of an instance file, each step with
    /// `budget` fuel. Refused, with the reason, when the bytes are not wasm,
    /// when they ask their host for anything, or when they lack a part an
    /// instance has.
    pub fn from_bytes(bytes: &[u8], budget: u64) -> Result<Sealed, String> {
        let mut config = wasmi::Config::default();
        config.consume_fuel(true);
        let interpreter = wasmi::Engine::new(&config);
        let module =
            wasmi::Module::new(&interpreter, bytes).map_err(|problem| format!("This is not a wasm file the interpreter can run: {problem}."))?;
        // The seal, checked: a sealed instance imports nothing.
        let asks = module.imports().len();
        if asks > 0 {
            let things = if asks == 1 { "thing" } else { "things" };
            return Err(format!("This instance file asks for {asks} {things} from its host; a sealed instance asks for nothing."));
        }
        let instance = Instance::new(&module, budget)?;
        Ok(Sealed { module, budget, instance: Some(instance) })
    }

    /// One step as bytes: an `Asked` as JSON in, the instance's answer out.
    fn step_bytes(&mut self, input: &[u8]) -> Result<Vec<u8>, String> {
        // (`take`: move the instance out of the field, leaving `None`.)
        let mut instance = match self.instance.take() {
            Some(instance) => instance,
            None => Instance::new(&self.module, self.budget)?,
        };
        // On a problem, `?` returns here and the instance is dropped: thrown
        // away. Only an instance that answered is put back.
        let answer = instance.step(input, self.budget)?;
        self.instance = Some(instance);
        Ok(answer)
    }
}

impl Stepper for Sealed {
    fn step_seeing(&mut self, asked: Asked, seen: &Seen) -> Result<Told, String> {
        // With nothing seen, these are the `Asked` alone, as always.
        let input = asked_bytes(&asked, seen)?;
        let answer = self.step_bytes(&input)?;
        serde_json::from_slice(&answer).map_err(|problem| format!("The instance's answer is not a step's answer: {problem}."))
    }
}

impl Instance {
    /// A fresh instance of the file, given nothing from this program: the
    /// list of what it may import is empty. Finds its memory and its three
    /// functions.
    fn new(module: &wasmi::Module, budget: u64) -> Result<Instance, String> {
        let mut store = wasmi::Store::new(module.engine(), ());
        // Making an instance may run the file's own start code, so it has a
        // budget too.
        store.set_fuel(budget).map_err(|problem| format!("The instance's budget cannot be set: {problem}."))?;
        let nothing = wasmi::Linker::<()>::new(module.engine());
        let made = nothing.instantiate_and_start(&mut store, module).map_err(|problem| broke("its start", &problem))?;
        let Some(memory) = made.get_memory(&store, "memory") else {
            return Err("This instance file shares no memory named `memory`.".to_string());
        };
        let give = made.get_typed_func::<u32, u32>(&store, "give").map_err(|problem| lacks("give", &problem))?;
        let step = made.get_typed_func::<(u32, u32), u64>(&store, "step").map_err(|problem| lacks("step", &problem))?;
        let take_back = made.get_typed_func::<(u32, u32), ()>(&store, "take_back").map_err(|problem| lacks("take_back", &problem))?;
        Ok(Instance { store, memory, give, step, take_back })
    }

    /// One step: give, write, step, read, take back, with `budget` fuel for
    /// all of it.
    fn step(&mut self, input: &[u8], budget: u64) -> Result<Vec<u8>, String> {
        self.store.set_fuel(budget).map_err(|problem| format!("The instance's budget cannot be set: {problem}."))?;
        let Ok(len) = u32::try_from(input.len()) else {
            return Err(format!("The step is too large to hand to the instance: {} bytes.", input.len()));
        };
        let place = self.give.call(&mut self.store, len).map_err(|problem| broke("give", &problem))?;
        // (`as usize`: a 32-bit place widened to this machine's size of place.)
        if self.memory.write(&mut self.store, place as usize, input).is_err() {
            return Err("The instance made room for the step outside its memory.".to_string());
        }
        let packed = self.step.call(&mut self.store, (place, len)).map_err(|problem| broke("step", &problem))?;
        let (answer_place, answer_len) = unpack(packed);
        let answer = self.read(answer_place, answer_len)?;
        self.take_back.call(&mut self.store, (answer_place, answer_len)).map_err(|problem| broke("take_back", &problem))?;
        Ok(answer)
    }

    /// The `len` bytes at `place` in the instance's memory. Checked against
    /// the memory's size first, so a wrong length cannot make this program
    /// set aside gigabytes for it.
    fn read(&self, place: u32, len: u32) -> Result<Vec<u8>, String> {
        let outside = "The instance answered at a place outside its memory.".to_string();
        let start = place as usize;
        let Some(end) = start.checked_add(len as usize) else {
            return Err(outside);
        };
        if end > self.memory.data_size(&self.store) {
            return Err(outside);
        }
        let mut answer = vec![0; len as usize];
        if self.memory.read(&self.store, start, &mut answer).is_err() {
            return Err(outside);
        }
        Ok(answer)
    }
}

/// An answer's place and length, from the one number `step` gives: the
/// place in the top 32 bits, the length in the bottom 32.
fn unpack(packed: u64) -> (u32, u32) {
    // (`as u32` keeps the bottom 32 bits of a number.)
    ((packed >> 32) as u32, packed as u32)
}

/// The sentence for a call into the instance that went wrong.
fn broke(function: &str, problem: &wasmi::Error) -> String {
    if problem.as_trap_code() == Some(wasmi::TrapCode::OutOfFuel) {
        return "The instance used up its budget for one step without answering; it was stopped.".to_string();
    }
    format!("The instance broke in `{function}`: {problem}; it was stopped.")
}

/// The sentence for a function the file lacks, or has in another shape.
fn lacks(function: &str, problem: &wasmi::Error) -> String {
    format!("This instance file has no function `{function}` of the shape an instance has: {problem}.")
}

/// Where `cargo build -p dry-instance --target wasm32-unknown-unknown --release`
/// puts the instance file, for the tests that need it.
#[cfg(test)]
pub const BUILT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm32-unknown-unknown/release/dry_instance.wasm");

/// The built instance file, opened; a test that needs it fails with how to
/// build it.
#[cfg(test)]
pub fn built() -> Sealed {
    Sealed::open(Path::new(BUILT))
        .unwrap_or_else(|problem| panic!("{problem} Build it first: cargo build -p dry-instance --target wasm32-unknown-unknown --release"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stepper::Direct;
    use crate::stop::Stop;
    use crate::toolbox::toolbox;
    use dry_core::engine::{Agent, Endpoint, Engine, Heard, Run, Want};
    use serde_json::json;
    use std::time::{Duration, Instant};

    // Most tests here run small wasm files written byte by byte, so they
    // need no built instance. Each byte is named; the wasm text of each file
    // is in the comment above the function that makes it. A wasm file is a
    // header, then numbered sections, each with its size first.

    /// The first eight bytes of every wasm file: the magic word and version 1.
    const HEADER: &[u8] = b"\0asm\x01\0\0\0";

    // The sections used here, by number.
    const TYPES: u8 = 1;
    const IMPORTS: u8 = 2;
    const FUNCTIONS: u8 = 3;
    const MEMORIES: u8 = 5;
    const GLOBALS: u8 = 6;
    const EXPORTS: u8 = 7;
    const CODE: u8 = 10;
    const DATA: u8 = 11;

    // The kinds of numbers, the start of a function type, and the kinds of
    // things a file exports.
    const I32: u8 = 0x7F;
    const I64: u8 = 0x7E;
    const FUNCTION_TYPE: u8 = 0x60;
    const A_FUNCTION: u8 = 0;
    const A_MEMORY: u8 = 2;

    // The few instructions used here.
    const UNREACHABLE: u8 = 0x00;
    const LOOP: u8 = 0x03;
    const IF: u8 = 0x04;
    const END: u8 = 0x0B;
    const BRANCH: u8 = 0x0C;
    const GLOBAL_GET: u8 = 0x23;
    const GLOBAL_SET: u8 = 0x24;
    const I32_CONST: u8 = 0x41;
    const I64_CONST: u8 = 0x42;
    /// What an `if` or a `loop` gives back: nothing.
    const NOTHING: u8 = 0x40;

    /// A `Told` as an instance writes it: an empty run that waits for nothing.
    const TOLD: &[u8] = br#"{"run":{"engine":"","turns":[],"stopped":false},"want":"nothing","problem":null}"#;

    /// A whole number in LEB128: seven bits a byte, lowest first, the top
    /// bit set while more bytes follow.
    fn leb(mut value: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        loop {
            let low = (value & 0x7F) as u8;
            value >>= 7;
            if value == 0 {
                bytes.push(low);
                return bytes;
            }
            bytes.push(low | 0x80);
        }
    }

    /// A positive number as `i64.const` takes it: LEB128 too, but signed, so
    /// a last byte whose 0x40 bit is set would read as negative; a zero byte
    /// is added after it.
    fn signed(value: u64) -> Vec<u8> {
        let mut bytes = leb(value);
        let looks_negative = bytes.last().is_some_and(|last| last & 0x40 != 0);
        if looks_negative {
            // (`if let Some(last)`: the last byte, to change it in place.)
            if let Some(last) = bytes.last_mut() {
                *last |= 0x80;
            }
            bytes.push(0);
        }
        bytes
    }

    /// Bytes with their count in front.
    fn counted(bytes: &[u8]) -> Vec<u8> {
        [leb(bytes.len() as u64), bytes.to_vec()].concat()
    }

    /// One section: its number, its size, its bytes.
    fn section(number: u8, bytes: &[u8]) -> Vec<u8> {
        [vec![number], counted(bytes)].concat()
    }

    /// One export: its name, its kind, and which one of that kind.
    fn export(name: &str, kind: u8, index: u8) -> Vec<u8> {
        [counted(name.as_bytes()), vec![kind, index]].concat()
    }

    /// One function's code: no local variables, the instructions, `end`.
    fn body(instructions: &[u8]) -> Vec<u8> {
        counted(&[&[0], instructions, &[END]].concat())
    }

    /// A file shaped like an instance, with its step function exported as
    /// `step_name` and doing `step_does`, and `data` at place 0. In wasm text:
    ///
    /// ```text
    /// (module
    ///   (memory (export "memory") 1)
    ///   (global (mut i32) (i32.const 0))
    ///   (func (export "give") (param i32) (result i32) (i32.const 1024))
    ///   (func (export "<step_name>") (param i32 i32) (result i64) <step_does>)
    ///   (func (export "take_back") (param i32 i32))
    ///   (data (i32.const 0) "<data>"))
    /// ```
    fn instance_like(step_name: &str, step_does: &[u8], data: &[u8]) -> Vec<u8> {
        let types = [vec![3], vec![FUNCTION_TYPE, 1, I32, 1, I32], vec![FUNCTION_TYPE, 2, I32, I32, 1, I64], vec![FUNCTION_TYPE, 2, I32, I32, 0]].concat();
        // Three functions, of types 0, 1 and 2.
        let functions = [3, 0, 1, 2];
        // One memory: one page (64 KiB), no maximum.
        let memories = [1, 0, 1];
        // One global: a 32-bit number, changeable (1), starting at 0.
        let globals = [1, I32, 1, I32_CONST, 0, END];
        let exports = [
            vec![4],
            export("memory", A_MEMORY, 0),
            export("give", A_FUNCTION, 0),
            export(step_name, A_FUNCTION, 1),
            export("take_back", A_FUNCTION, 2),
        ]
        .concat();
        // 1024 in LEB128 is 0x80 0x08.
        let code = [vec![3], body(&[I32_CONST, 0x80, 0x08]), body(step_does), body(&[])].concat();
        // One block of data, in memory 0, at the place `i32.const 0` says.
        let data = [vec![1, 0, I32_CONST, 0, END], counted(data)].concat();
        [
            HEADER.to_vec(),
            section(TYPES, &types),
            section(FUNCTIONS, &functions),
            section(MEMORIES, &memories),
            section(GLOBALS, &globals),
            section(EXPORTS, &exports),
            section(CODE, &code),
            section(DATA, &data),
        ]
        .concat()
    }

    /// `(module (import "host" "clock" (func)))`: a file that asks its host
    /// for one thing.
    fn asks_for_a_clock() -> Vec<u8> {
        // One type: a function that takes and gives nothing.
        let types = [1, FUNCTION_TYPE, 0, 0];
        // One import: `host.clock`, a function of type 0.
        let imports = [vec![1], counted(b"host"), counted(b"clock"), vec![A_FUNCTION, 0]].concat();
        [HEADER.to_vec(), section(TYPES, &types), section(IMPORTS, &imports)].concat()
    }

    /// A step that answers with `TOLD` the first time, and loops forever
    /// every time after, in wasm text:
    ///
    /// ```text
    /// (if (global.get 0) (then (loop $again (br $again))))
    /// (global.set 0 (i32.const 1))
    /// (i64.const <TOLD's length>)    ;; place 0, length TOLD's
    /// ```
    fn answers_once_then_loops() -> Vec<u8> {
        let step = [
            vec![GLOBAL_GET, 0, IF, NOTHING, LOOP, NOTHING, BRANCH, 0, END, END],
            vec![I32_CONST, 1, GLOBAL_SET, 0],
            [vec![I64_CONST], signed(TOLD.len() as u64)].concat(),
        ]
        .concat();
        instance_like("step", &step, TOLD)
    }

    /// A small budget, so a test that loops is stopped in a moment.
    const SMALL_BUDGET: u64 = 100_000;

    fn helper() -> Agent {
        let engine = Engine::read("helper", "Helps with files.\n\n## tools\n- read\n- terminal\n\n## instructions\nYou are the helper.\n").unwrap();
        let endpoint = Endpoint::read("test", "A test server.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n").unwrap();
        Agent::new(engine, &toolbox(Path::new("/"), Stop::new()).cards(), endpoint).unwrap()
    }

    fn asked(run: Run, heard: Option<Heard>) -> Asked {
        Asked { agent: helper(), run, heard }
    }

    /// A chat reply's body: words, and at most one call.
    fn reply(words: &str, call: Option<(&str, serde_json::Value)>) -> Heard {
        let calls = match call {
            Some((name, with)) => json!([{ "id": "a", "function": { "name": name, "arguments": with.to_string() } }]),
            None => json!([]),
        };
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    /// A conversation that goes through every kind of step: the person, the
    /// model, a tool, a yes, a refused hear, and a stop.
    fn script() -> Vec<Heard> {
        vec![
            Heard::Said("What is in notes.txt?".into()),
            reply("I will look.", Some(("read", json!({ "path": "notes.txt" })))),
            Heard::CameBack { words: "   1  hello".into(), failed: false },
            reply("Counting.", Some(("terminal", json!({ "command": "wc -l notes.txt" })))),
            Heard::Allowed(true),
            Heard::CameBack { words: "1 notes.txt\n[exit 0]".into(), failed: false },
            reply("It says hello, on one line.", None),
            // Not waited for: refused, with a problem.
            Heard::Allowed(true),
            Heard::Said("Thanks.".into()),
            Heard::Stopped,
        ]
    }

    #[test]
    fn a_file_that_asks_its_host_for_anything_is_refused() {
        let problem = Sealed::from_bytes(&asks_for_a_clock(), SMALL_BUDGET).err().unwrap();
        assert_eq!(problem, "This instance file asks for 1 thing from its host; a sealed instance asks for nothing.");
    }

    #[test]
    fn bytes_that_are_not_wasm_are_refused() {
        let problem = Sealed::from_bytes(b"not a wasm file", SMALL_BUDGET).err().unwrap();
        assert!(problem.starts_with("This is not a wasm file the interpreter can run: "), "{problem}");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_named() {
        let problem = Sealed::open(Path::new("/no/such/instance.wasm")).err().unwrap();
        assert!(problem.starts_with("/no/such/instance.wasm: cannot be read: "), "{problem}");
    }

    #[test]
    fn a_file_without_a_step_function_is_refused() {
        let problem = Sealed::from_bytes(&instance_like("stop", &[I64_CONST, 0], b""), SMALL_BUDGET).err().unwrap();
        assert!(problem.starts_with("This instance file has no function `step` of the shape an instance has: "), "{problem}");
    }

    #[test]
    fn a_hand_made_instance_answers_a_step() {
        let mut sealed = Sealed::from_bytes(&answers_once_then_loops(), SMALL_BUDGET).unwrap();
        let told = sealed.step(asked(Run::new("helper"), None)).unwrap();
        assert_eq!(told, Told { run: Run::default(), want: Want::Nothing, problem: None });
    }

    #[test]
    fn an_instance_that_loops_is_stopped_and_a_fresh_one_answers_the_next_step() {
        let mut sealed = Sealed::from_bytes(&answers_once_then_loops(), SMALL_BUDGET).unwrap();
        assert!(sealed.step(asked(Run::new("helper"), None)).is_ok());
        // The same instance now loops: the budget stops it.
        let problem = sealed.step(asked(Run::new("helper"), None)).unwrap_err();
        assert_eq!(problem, "The instance used up its budget for one step without answering; it was stopped.");
        // It was thrown away; the fresh one answers, as the first did.
        assert!(sealed.step(asked(Run::new("helper"), None)).is_ok());
    }

    #[test]
    fn an_instance_that_breaks_is_a_sentence_every_time() {
        let mut sealed = Sealed::from_bytes(&instance_like("step", &[UNREACHABLE], b""), SMALL_BUDGET).unwrap();
        for _ in 0..2 {
            let problem = sealed.step(asked(Run::new("helper"), None)).unwrap_err();
            assert!(problem.starts_with("The instance broke in `step`: "), "{problem}");
            assert!(problem.ends_with("; it was stopped."), "{problem}");
        }
    }

    #[test]
    fn an_answer_placed_outside_the_memory_is_refused() {
        // Place 65536 (just past the one page), length 10.
        let step = [vec![I64_CONST], signed((65_536 << 32) | 10)].concat();
        let mut sealed = Sealed::from_bytes(&instance_like("step", &step, b""), SMALL_BUDGET).unwrap();
        let problem = sealed.step(asked(Run::new("helper"), None)).unwrap_err();
        assert_eq!(problem, "The instance answered at a place outside its memory.");
    }

    #[test]
    fn an_answer_that_is_not_a_told_is_refused() {
        let step = [vec![I64_CONST], signed(5)].concat();
        let mut sealed = Sealed::from_bytes(&instance_like("step", &step, b"hello"), SMALL_BUDGET).unwrap();
        let problem = sealed.step(asked(Run::new("helper"), None)).unwrap_err();
        assert!(problem.starts_with("The instance's answer is not a step's answer: "), "{problem}");
    }

    #[test]
    fn a_place_and_a_length_unpack_from_one_number() {
        assert_eq!(unpack((0x0001_2340 << 32) | 77), (0x0001_2340, 77));
    }

    #[test]
    fn a_signed_number_gets_a_zero_byte_when_its_last_byte_looks_negative() {
        assert_eq!(signed(5), vec![5]);
        assert_eq!(signed(80), vec![0xD0, 0x00]);
    }

    // The tests below need the built instance file.

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn the_built_file_and_the_engine_directly_give_the_same_told_for_each_step() {
        let mut sealed = built();
        let mut run = Run::new("helper");
        for heard in script() {
            let sealed_wants = sealed.step(asked(run.clone(), None)).unwrap();
            assert_eq!(sealed_wants, Direct.step(asked(run.clone(), None)).unwrap());
            let sealed_told = sealed.step(asked(run.clone(), Some(heard.clone()))).unwrap();
            assert_eq!(sealed_told, Direct.step(asked(run.clone(), Some(heard))).unwrap());
            run = sealed_told.run;
        }
        assert!(run.stopped);
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn two_sealed_instances_side_by_side_keep_separate_runs() {
        let mut first = built();
        let mut second = built();
        let mut first_run = Run::new("helper");
        let mut second_run = Run::new("helper");
        for (first_says, second_says) in [("one", "two"), ("three", "four")] {
            first_run = first.step(asked(first_run, Some(Heard::Said(first_says.into())))).unwrap().run;
            second_run = second.step(asked(second_run, Some(Heard::Said(second_says.into())))).unwrap().run;
            first_run = first.step(asked(first_run, Some(reply(first_says, None)))).unwrap().run;
            second_run = second.step(asked(second_run, Some(reply(second_says, None)))).unwrap().run;
        }
        assert_eq!(first_run.reply(), Some("three"));
        assert_eq!(second_run.reply(), Some("four"));
        assert_eq!((first_run.turns.len(), second_run.turns.len()), (4, 4));
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn one_step_on_a_run_of_thirty_turns_takes_this_long() {
        let mut run = Run::new("helper");
        while run.turns.len() < 30 {
            for heard in [
                Heard::Said("What is in notes.txt?".into()),
                reply("I will look.", Some(("read", json!({ "path": "notes.txt" })))),
                Heard::CameBack { words: "   1  hello\n".repeat(20), failed: false },
                reply("It says hello, twenty times.", None),
            ] {
                run = Direct.step(asked(run, Some(heard))).unwrap().run;
            }
        }
        let next = Heard::Said("And now?".into());
        let mut sealed = built();
        let direct_time = time_of(&mut Direct, &asked(run.clone(), Some(next.clone())));
        let sealed_time = time_of(&mut sealed, &asked(run.clone(), Some(next)));
        println!(
            "One step on a run of {} turns ({} bytes asked): directly {direct_time:?}, sealed {sealed_time:?}.",
            run.turns.len(),
            serde_json::to_vec(&asked(run, None)).unwrap().len()
        );
    }

    /// The middle time of 21 steps, each with the same `Asked`.
    fn time_of(stepper: &mut dyn Stepper, asked: &Asked) -> Duration {
        let mut times = Vec::new();
        for _ in 0..21 {
            let started = Instant::now();
            stepper.step(asked.clone()).unwrap();
            times.push(started.elapsed());
        }
        times.sort();
        times[times.len() / 2]
    }
}
