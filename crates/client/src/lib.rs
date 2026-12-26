//! The client: reaches a server on another machine, checks it is the
//! machine that was paired with, and keeps a mirror of its instances. It
//! runs nothing itself; it shows and steers.
//!
//! ```text
//!   pair(invite, device) ─────────────────────────► SavedPairing   (saved by the app)
//!   look(address, port) ─► Looked ─► confirmed() ─► pair_typed(…) ─► SavedPairing
//!
//!   Remote::start(kept) ─► Remote: Instances   (list / open / act / version / status)
//!                            ├── listen loop: the stream of changes ─► mirror
//!                            └── send loop:   actions ─► the server
//!   Remote::start_telling(kept, changed)       the same, and `()` on `changed` after each change
//!
//!   LocalHost { port, pin, token } ─► hello / quit / call / wait    the host on this very machine, with no pairing
//!
//!   FarSessions::of(kept) ─► list / may / open / stop / remove      a paired server's sessions, asked about
//!   RemoteMachine::new(kept, "shell-3") ─► impl Machine             one of them, shown and typed into from here
//!                            ├── following: its output stream ─► what the pump takes
//!                            └── outbox:    keys, sizes ─► the server
//! ```
//!
//! | file          | its one job |
//! |---------------|-------------|
//! | `pinned.rs`   | the check of who the server is: its key's pin |
//! | `connect.rs`  | an HTTP agent whose TLS uses that check |
//! | `calls.rs`    | one call: send, get the status and the body |
//! | `remote/actions.rs` of the core | what an action becomes on the wire, and what an answer means |
//! | `pairing.rs`  | trading the code for a token, once |
//! | `remote.rs`   | `Remote`: the server's instances behind the `Instances` seam |
//! | `threads.rs`  | the two loops that do the network for a `Remote` |
//! | `local.rs`    | the host on this very machine, reached with the token of its own file |
//! | `sessions.rs` | a paired server's sessions: the list, the switches, open, stop, remove |
//! | `terminal.rs` | `RemoteMachine`: one far session as a machine a pump drives |
//! | `following.rs`| the loop that reads that session's output stream, and tries again when it is lost |
//! | `outbox.rs`   | the loop that sends its keys and sizes, in order, never twice and never late |
//! | `standing.rs` | what those share, and what the app reads of it |
//!
//! Native only (computers and phones): it needs sockets, so a browser page
//! uses its own client instead.

mod calls;
mod connect;
mod following;
mod local;
mod outbox;
mod pairing;
mod pinned;
mod remote;
mod sessions;
mod standing;
mod terminal;
mod threads;

pub use connect::{KEY_DIFFERS, MOST_QUIET};
pub use calls::Reply;
pub use local::{Greeted, LocalHost, MOST_WAIT_SECONDS, answered};
pub use pairing::{Confirmed, SavedPairing, Looked, look, pair, pair_typed};
pub use pinned::{Learn, Pinned};
pub use remote::{Line, Remote};
pub use sessions::FarSessions;
pub use standing::{Link, Linked, MOST_BUFFERED, Over, Standing};
pub use terminal::{ONLY_A_TERMINAL, RemoteMachine, TERMINAL};
pub use dry_core::remote::{MOST_WAIT, wait_before};
