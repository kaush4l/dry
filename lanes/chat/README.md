# dry chat, on its own

The chat is a page of the app (`ui/pages/chat.md`, drawn by `crates/app/src/chat.rs`). Its engine
(`crates/engine`) and what the page does (`crates/chat`) are dry's crates; this lane draws the same
chat with Topcoat or with GPUI on their own, to try both UIs. One of the two, picked when built:

```bash
cargo run -p chat-pages --features topcoat     # HTML from a server: http://127.0.0.1:8170
cargo run -p chat-pages --features gpui        # a window on this Mac
trunk serve                                    # GPUI as wasm in a browser tab: http://127.0.0.1:8171
```

What the chat writes (settings, new engines, history) goes to `app/` here (in a browser, to the
page's storage), over the files `crates/chat/shipped/` ships. `fonts/` (Inter, Fira Mono; SIL OFL)
go into the wasm build only: a browser lets a page use no installed font.

The lane's GPUI page is built with gpui-pre 0.3.12, the app's with gpui 0.3.0: two copies of one
page until the lane's is dropped.
