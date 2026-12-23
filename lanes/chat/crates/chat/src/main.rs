//! dry-chat: talk with a model through an engine, and see everything it is sent before it is sent.
//! The page is drawn by one of two, picked when the app is built:
//!
//! ```text
//! cargo run --features topcoat     HTML from a server: http://127.0.0.1:8170
//! cargo run --features gpui        a window on this Mac
//! trunk serve                      GPUI compiled to wasm: the whole app in a browser tab, :8171
//! ```
//!
//! Both draw what `chat.rs` gives them; neither knows the engine's insides.

#[cfg(all(feature = "topcoat", feature = "gpui"))]
compile_error!("build with one page: --features topcoat or --features gpui, not both");
#[cfg(not(any(feature = "topcoat", feature = "gpui")))]
compile_error!("build with a page: --features topcoat or --features gpui");

/// The tools built in, over themes of the lane's own: the lane has no app state, so a theme the
/// model picks is only kept here, and shown in the prompt's context, and `app` and `screen` answer
/// that no app is open.
#[cfg(any(feature = "topcoat", feature = "gpui"))]
fn tools() -> engine::Toolbox {
    let named = |name: &str| (name.to_string(), vec!["light".to_string(), "dark".to_string()]);
    chat::toolbox(std::sync::Arc::new(std::sync::Mutex::new(chat::Themes::of(vec![named("Default"), named("Terminal")]))), &chat::Desk::closed())
}

#[cfg(feature = "gpui")]
mod gpui_page;
#[cfg(feature = "topcoat")]
mod topcoat_page;

#[cfg(all(feature = "topcoat", not(target_family = "wasm")))]
fn main() {
    topcoat_page::main();
}

#[cfg(all(feature = "gpui", not(target_family = "wasm")))]
fn main() {
    gpui_page::main();
}

// In a browser the page starts the app (gpui_page::start, called by the page's loader).
#[cfg(target_family = "wasm")]
fn main() {}

