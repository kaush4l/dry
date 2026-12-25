//! dry-agent: the first host. A terminal program that runs one engine in
//! one folder, and the parts an app uses to do the same.
//!
//! The engine in `dry-core` only decides: it says what the run waits for,
//! and takes what came back. This crate does what it decides, one part per
//! file, each part behind a trait so it can be tested alone:
//!
//! | file | the part | the trait | real | for tests |
//! |---|---|---|---|---|
//! | `transport.rs` | sends one request to the model server, shows the answer as it grows, cuts it off on a stop | `Transport` | `Http` | `Recorded` |
//! | `disk.rs` | the files the engine may touch | `Folder` (core) | `DiskFolder` | `MemoryFolder` (core) |
//! | `terminal.rs` | runs a command in the folder | `Tool` (core) | `Terminal`, `run_in` | |
//! | `machine.rs` | this computer, as the tools reach it: the folder's files, and a command | `Machine` (core) | `NativeMachine` | `MemoryMachine` (core) |
//! | `computer/` | what an agent does on this computer: its folder's files, its commands, what goes on, and what a server of its says | | `Computer` | |
//! | `ptys.rs` | the terminals that stay open, for the whole program: a shell or an agent's own program in a real terminal | | `Ptys`, `ptys::answer` | `Scripted` (core) |
//! | `pty.rs` | makes one such terminal and starts a program in it: the calls to the system | | `pty::open` | |
//! | `session.rs` | a run inside a program's own session, and the server its tools are at | | `session::ask` | |
//! | `piped.rs` | the programs that stay with plain pipes, for the whole program: an MCP server | | `piped::answer` | `piped::Scripted` (core) |
//! | `shell.rs` | `sh -c` for one line, or why this system starts none | | `shell`, `CANNOT_START` | |
//! | `toolbox.rs` | the tools this host offers | | `toolbox` | |
//! | `stop.rs` | the person's stop, seen across threads; one per job | | `Stop` | |
//! | `saved.rs` | where the run is kept | `Keeper` | `InFile` | `Refusing` |
//! | `stepper.rs` | runs one step of the engine, directly or through the sealed file | `Stepper` | `Direct` | `Broken`, `BreaksAtTheFirstResult` |
//! | `sealed.rs` | runs that step inside a sealed instance file | `Stepper` | `Sealed` | |
//! | `host.rs` | the loop: want, do, hear, keep; a tool's result kept until heard | | `Host`, `Undelivered` | |
//! | `approver.rs` | asks the person yes or no, on a terminal | `Approver` | `AskInTerminal` | `Always` |
//! | `front.rs` | what the person sees and types, on a terminal | | `talk`, `converse` | |
//! | `progress.rs` | the text shown for each step, and for the words as they come | | `Progress`, `printable` | |
//! | `arguments.rs` | what the program was started with, and which endpoint file | | `read`, `model_file`, `usage` | |
//! | `clock.rs` | the time on this computer, for an engine's clock artifact | | `now` | |
//!
//! `main.rs` only reads the arguments and wires these together. An app uses
//! the same parts without `front.rs` and `approver.rs`: it runs `Host::step`
//! on a background thread, shows `Happened::Asking` as a question, and gives
//! the answer with `Host::answer`.
//!
//! (`Stepper`, not runner: the app has its own `Runner`, which does one
//! slow thing for an instance. The two are different jobs.)

pub mod approver;
pub mod arguments;
pub mod clock;
// (`unix`: a Mac and Linux. On Windows a command and all it started are ended another way.)
#[cfg(unix)]
pub mod computer;
pub mod disk;
pub mod front;
pub mod host;
pub mod machine;
pub mod piped;
pub mod program;
pub mod progress;
mod pty;
pub mod ptys;
pub mod shell;
pub mod stepper;
pub mod saved;
pub mod sealed;
pub mod session;
pub mod stop;
pub mod terminal;
pub mod toolbox;
pub mod transport;

// What an app needs, by its short name: `dry_agent::Host`, not
// `dry_agent::host::Host`.
pub use disk::DiskFolder;
pub use host::{Happened, Host, Undelivered};
pub use machine::NativeMachine;
pub use stepper::{Direct, Stepper};
pub use saved::{InFile, Keeper};
pub use sealed::Sealed;
pub use stop::Stop;
pub use terminal::Terminal;
pub use toolbox::toolbox;
pub use transport::{Http, Reply, Transport};

// (`#[cfg(test)]`: this module is built only for the tests.)
#[cfg(test)]
mod scratch;
