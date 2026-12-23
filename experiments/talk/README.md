# talk: an experiment

A person and an agent talk while the agent works. What it is for, what was found, and what should go
into the app: [docs/full-duplex.md](../../docs/full-duplex.md).

It is a workspace of its own: the app's build never sees it. It uses the app's engine
(`crates/engine`) by its path, unchanged.

| File | What it is |
|---|---|
| `src/inbox.rs` | what the person says during a request, and how a worker is made to read it |
| `src/work.rs` | how the work stands, in facts; the status line, made without a model |
| `src/speaker.rs` | the light request that answers for the worker |
| `src/talk.rs` | the two run together |
| `src/server.rs` | the model's server, its answer read word by word |
| `src/runs.rs` | real runs, kept in `runs/` |
| `tests/talk.rs` | each promise, with models that are scripts |
| `voice/voice.swift` | macOS's own ear and voice, on sound files |

```sh
cargo test                                      # on this computer
cargo test --target wasm32-unknown-unknown      # the same tests, as wasm
cargo run --release -- run speaker corrections  # needs the model's server at 127.0.0.1:8873
cargo run --release -- exam speaker             # the speaker alone, on moments the runs kept

sh voice/sounds.sh                              # makes the sound files with `say`; plays nothing
swiftc -O -swift-version 5 -parse-as-library voice/voice.swift -o voice/bin/voice
voice/bin/voice turn voice/sounds/*.wav         # end of speech to first sound
```

Nothing here opens a microphone or plays a sound.
