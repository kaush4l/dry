//! The real runs need a model's server, so only a computer has them; as wasm the program is empty.

#[cfg(not(target_family = "wasm"))]
mod runs;

#[cfg(not(target_family = "wasm"))]
fn main() -> std::io::Result<()> {
    runs::main()
}

#[cfg(target_family = "wasm")]
fn main() {}
