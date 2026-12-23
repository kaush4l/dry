//! Runs before the app is compiled (Java: a Maven plugin that generates
//! sources). It reads the component library's own list of what it has:
//! every `pub mod` in gpui-component's `src/lib.rs`, the version this app is
//! built with, and each module's first `//!` line. So the library page lists
//! every component the library has, by name, and no Rust file lists them by
//! hand: a new library version brings its new components.
//!
//! It also checks that none is forgotten: each is an element of ours
//! (`ui/elements/`), or `ui/library.md` says why not.
//!
//! And it builds the sealed instance the app carries (`carry_the_instance`):
//! the engine compiled to one `.wasm` file, which the app keeps inside its
//! own program, so a desktop, a phone and a browser page all run the same
//! file and nobody has to build or copy it by hand.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

// The core's own reader of Markdown, shared by source: the list needs only
// some of what it reads.
#[allow(dead_code)]
#[path = "../core/src/ui/outline.rs"]
mod outline;

fn main() {
    let lib = library_source().unwrap_or_else(|problem| panic!("gpui-component's source not found: {problem}"));
    println!("cargo::rerun-if-changed={}", lib.display());
    println!("cargo::rerun-if-changed=../../Cargo.lock");
    let text = std::fs::read_to_string(&lib).unwrap_or_else(|e| panic!("{}: {e}", lib.display()));
    let source = lib.parent().expect("lib.rs is in src/");

    let mut code = String::from("// Written by crates/app/build.rs from gpui-component's src/lib.rs.\n\n");
    code.push_str("/// Every module the component library has, by name, with its first `//!` line.\n");
    code.push_str("pub const MODULES: &[(&str, &str)] = &[\n");
    let modules: Vec<&str> = text.lines().filter_map(|line| line.trim().strip_prefix("pub mod ")?.strip_suffix(';')).collect();
    let forgotten = forgotten(&modules);
    if !forgotten.is_empty() {
        panic!("{}", forgotten.join("\n"));
    }
    for name in modules {
        writeln!(code, "    ({name:?}, {:?}),", about(source, name)).unwrap();
    }
    code.push_str("];\n");

    let out = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("library.rs");
    std::fs::write(out, code).expect("write the library's list");

    carry_the_instance();
}

/// The folder of the instance's own build, inside this build's output
/// folder (`OUT_DIR`), the one place cargo lets a build script write. Its
/// own folder on purpose: cargo locks a build folder while it builds, and
/// the cargo that runs this script holds `target/` until the script ends,
/// so a second cargo building into `target/` would wait for it forever.
const INSTANCE_BUILD: &str = "instance-build";

/// The browser's machine, which the instance is built for.
const WASM: &str = "wasm32-unknown-unknown";

/// Builds `crates/instance` for the browser's machine (wasm32), optimised,
/// and puts the file in this build's output folder as `instance.wasm`. The
/// app takes it in with `include_bytes!` (`instances/sealed.rs`), so the
/// file is part of the app's program on every target.
///
/// It runs only when the instance's or the core's source changed (the
/// `rerun-if-changed` lines); then the second cargo itself rebuilds only
/// what changed, as any cargo does.
fn carry_the_instance() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // The instance is the core's engine and nothing else: these are its source.
    for watched in ["crates/instance", "crates/core/src", "crates/core/build.rs", "crates/core/Cargo.toml"] {
        println!("cargo::rerun-if-changed={}", workspace.join(watched).display());
    }
    if let Some(missing) = wasm_target_missing() {
        panic!("{missing}");
    }
    let out = Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).to_path_buf();
    let target_dir = out.join(INSTANCE_BUILD);
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut build = std::process::Command::new(cargo);
    build
        .current_dir(&workspace)
        .args(["build", "--package", "dry-instance", "--target", WASM, "--release", "--offline", "--locked"])
        .arg("--target-dir")
        .arg(&target_dir);
    // The cargo running this script hands it settings meant for the app's
    // own build; the second cargo would read them as its own. Its flags are
    // for another machine (a Mac, a phone), and clippy's wrapper would make
    // every switch between `cargo clippy` and `cargo build` rebuild the file.
    for meant_for_the_app in ["CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "CARGO_TARGET_DIR", "CARGO_BUILD_TARGET"] {
        build.env_remove(meant_for_the_app);
    }
    let output = build.output().unwrap_or_else(|problem| panic!("the instance could not be built: cargo did not start: {problem}"));
    if !output.status.success() {
        panic!("the instance could not be built:\n{}", String::from_utf8_lossy(&output.stderr));
    }
    let built = target_dir.join(WASM).join("release/dry_instance.wasm");
    let carried = out.join("instance.wasm");
    std::fs::copy(&built, &carried).unwrap_or_else(|problem| panic!("{}: not copied into the app: {problem}", built.display()));
}

/// Why the instance cannot be built here, when the compiler has no
/// standard library for the browser's machine: what to run to add it.
/// Without it, the build stops with this sentence instead of cargo's own
/// pages of errors. (Not run in a test: it needs the target removed.)
fn wasm_target_missing() -> Option<String> {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let asked = std::process::Command::new(rustc).args(["--print", "target-libdir", "--target", WASM]).output();
    let libdir = match asked {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout).trim().to_string(),
        // A compiler that cannot even say is left to cargo, which says why.
        _ => return None,
    };
    if Path::new(&libdir).is_dir() {
        return None;
    }
    Some(format!("The app carries an instance built for {WASM}, and this compiler has no standard library for it. Run: rustup target add {WASM}"))
}

/// What is wrong with how our elements cover the library's components
/// (`modules`): one that is neither an element nor in `ui/library.md`, or
/// both; a line there that names no component. One line each.
fn forgotten(modules: &[&str]) -> Vec<String> {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui");
    println!("cargo::rerun-if-changed={}", ui.join("elements").display());
    println!("cargo::rerun-if-changed={}", ui.join("library.md").display());
    let text = match std::fs::read_to_string(ui.join("library.md")) {
        Ok(text) => text,
        Err(e) => return vec![format!("ui/library.md: cannot read it: {e}")],
    };
    let list = outline::read(&text);
    let mut problems: Vec<String> = list.problems.iter().map(|(number, problem)| format!("ui/library.md, line {number}: {problem}")).collect();
    let lines: Vec<&outline::Line> = list.sections.iter().flat_map(|section| &section.lines).collect();
    // The library writes a name with `_`; our files, with `-`.
    let modules: Vec<String> = modules.iter().map(|module| module.replace('_', "-")).collect();

    for module in &modules {
        let element = ui.join("elements").join(format!("{module}.md")).is_file();
        let said = lines.iter().filter(|line| line.key == *module).count();
        match (element, said) {
            (true, 0) | (false, 1) => {}
            (true, _) => problems.push(format!("ui/library.md: {module} is an element now, so it goes from the list")),
            (false, 0) => problems.push(format!("the library's {module}: add ui/elements/{module}.md, or say why not in ui/library.md")),
            (false, _) => problems.push(format!("ui/library.md: {module} is there twice")),
        }
    }
    for line in lines {
        if !modules.contains(&line.key) {
            problems.push(format!("ui/library.md, line {}: the library has no {}", line.number, line.key));
        }
        if line.value.is_none() {
            problems.push(format!("ui/library.md, line {}: say why {} is not an element", line.number, line.key));
        }
    }
    problems
}

/// gpui-component's `src/lib.rs`, where cargo keeps the version this app is
/// built with: asked of cargo itself, offline, from the lock file.
fn library_source() -> Result<PathBuf, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    // Only what the platform being built needs: others' packages may not be downloaded.
    let target = std::env::var("TARGET").expect("cargo sets TARGET");
    let output = std::process::Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--offline", "--locked", "--filter-platform", &target, "--manifest-path"])
        .arg(&manifest)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    let packages = metadata["packages"].as_array().ok_or("no packages in cargo metadata")?;
    let library = packages.iter().find(|package| package["name"] == "gpui-component").ok_or("no gpui-component")?;
    let manifest_path = library["manifest_path"].as_str().ok_or("no manifest_path")?;
    Ok(Path::new(manifest_path).parent().ok_or("a manifest is in a folder")?.join("src/lib.rs"))
}

/// What a module says it is: its first `//!` paragraph, else the `///`
/// paragraph over its first `pub struct`, else nothing.
fn about(source: &Path, name: &str) -> String {
    let file = [source.join(format!("{name}.rs")), source.join(name).join("mod.rs")].into_iter().find(|file| file.is_file());
    let text = file.and_then(|file| std::fs::read_to_string(file).ok()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let module = paragraph(lines.iter().copied().skip_while(|line| !line.starts_with("//!")), "//!");
    if !module.is_empty() {
        return module;
    }
    // The doc lines right over the first `pub struct`, read upwards.
    let Some(at) = lines.iter().position(|line| line.starts_with("pub struct ")) else { return String::new() };
    let over: Vec<&str> = lines[..at].iter().rev().copied().skip_while(|line| line.starts_with("#[")).take_while(|line| line.starts_with("///")).collect();
    paragraph(over.into_iter().rev(), "///")
}

/// The first paragraph of doc lines that start with `marker`, as one line.
fn paragraph<'a>(lines: impl Iterator<Item = &'a str>, marker: &str) -> String {
    let words: Vec<&str> = lines.map_while(|line| line.strip_prefix(marker)).map(str::trim).take_while(|line| !line.is_empty()).collect();
    words.join(" ")
}
