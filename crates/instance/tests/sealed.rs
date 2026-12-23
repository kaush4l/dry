//! The proof of the seal: the built `.wasm` file declares no imports, so it
//! cannot ask the machine for anything. Checked by reading the file itself,
//! with a small reader of the wasm format written here.
//!
//! A wasm file is a header, then sections one after another:
//!
//! ```text
//!   \0asm  01 00 00 00   │ id │ size │ size bytes │ id │ size │ ... │
//!   magic  version       └──── one section ───────┘
//! ```
//!
//! Section 2 lists the imports; its body starts with how many there are.
//! Numbers here are written in LEB128: seven bits a byte, lowest first, the
//! top bit set while more bytes follow.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The section that lists what a file imports.
const IMPORTS: u8 = 2;

/// The first eight bytes of every wasm file: the magic word and version 1.
const HEADER: &[u8] = b"\0asm\x01\0\0\0";

/// How many imports a wasm file declares, or why it is not a wasm file.
fn imports(file: &[u8]) -> Result<usize, String> {
    let Some(mut rest) = file.strip_prefix(HEADER) else {
        return Err("it does not start like a wasm file".to_string());
    };
    // (`split_first`: the first byte, and the bytes after it; `&id` copies
    // that byte out.)
    while let Some((&id, after_id)) = rest.split_first() {
        let (size, after_size) = number(after_id)?;
        let Some(body) = after_size.get(..size) else {
            return Err(format!("section {id} runs past the end of the file"));
        };
        if id == IMPORTS {
            return Ok(number(body)?.0);
        }
        rest = &after_size[size..];
    }
    Ok(0)
}

/// One LEB128 number, and the bytes after it.
fn number(bytes: &[u8]) -> Result<(usize, &[u8]), String> {
    let mut value = 0;
    // A 32-bit number takes at most five bytes.
    for (index, byte) in bytes.iter().enumerate().take(5) {
        value |= usize::from(byte & 0x7F) << (7 * index);
        if byte & 0x80 == 0 {
            return Ok((value, &bytes[index + 1..]));
        }
    }
    Err("a number in the file does not end".to_string())
}

/// Where `cargo build --target wasm32-unknown-unknown --release` puts the file.
fn built() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/wasm32-unknown-unknown/release/dry_instance.wasm")
}

/// The code the instance is built from: this crate's and the engine's.
fn sources() -> [PathBuf; 2] {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    [here.join("src/lib.rs"), here.join("../core/src/engine")]
}

/// When a file, or the newest file in a folder and the folders inside it,
/// was last changed.
fn last_changed(path: &Path) -> Result<SystemTime, String> {
    let about = std::fs::metadata(path).map_err(|problem| format!("{}: {problem}", path.display()))?;
    let mut newest = about.modified().map_err(|problem| format!("{}: {problem}", path.display()))?;
    if !about.is_dir() {
        return Ok(newest);
    }
    let entries = std::fs::read_dir(path).map_err(|problem| format!("{}: {problem}", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|problem| format!("{}: {problem}", path.display()))?;
        newest = newest.max(last_changed(&entry.path())?);
    }
    Ok(newest)
}

#[test]
#[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
fn the_built_instance_imports_nothing() {
    let file = std::fs::read(built()).unwrap_or_else(|problem| panic!("{}: {problem}. Build it first.", built().display()));
    let built_at = last_changed(&built()).unwrap();
    for source in sources() {
        let changed_at = last_changed(&source).unwrap();
        assert!(built_at >= changed_at, "{} changed after the instance was built. Build it again.", source.display());
    }
    assert_eq!(imports(&file), Ok(0), "{}", built().display());
}

#[test]
fn the_reader_sees_an_import_when_there_is_one() {
    // A header, then section 2 of one byte: a count of one import.
    let one = [HEADER, &[IMPORTS, 1, 1]].concat();
    assert_eq!(imports(&one), Ok(1));
    assert_eq!(imports(HEADER), Ok(0));
    assert!(imports(b"not wasm").is_err());
    assert!(imports(&[HEADER, &[IMPORTS, 9]].concat()).is_err());
}
