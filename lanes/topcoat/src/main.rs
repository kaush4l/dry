//! dry's kernel, written with Topcoat: one process on this Mac, the pages it serves, and the
//! instances it runs. Their state is in files (history/, engines/, state/), never only in memory.
//! The look (dry's themes and pets) and the Linux machines (unkernel) are dry's own.
//!
//!   cargo run                          templates from engines/*.md, the model on this machine
//!   cargo run -- --db engines.db       templates from SQLite instead
//!   DRY_MODEL=scripted cargo run       no model: a script that counts, to try the page
//!   DRY_UNKERNEL=folder cargo run      the Linux machine's files (default: unkernel/ here)
//!
//! Then open http://127.0.0.1:8084

mod assets;
mod engine;
mod history;
mod inference;
mod kernel;
mod look;
mod pages;
mod runner;
mod template;

use std::path::PathBuf;
use std::sync::Arc;

use topcoat::router::Router;

use crate::assets::Unkernel;
use crate::history::MarkdownHistory;
use crate::inference::{ChatInference, Inference, Scripted};
use crate::kernel::Kernel;
use crate::template::{MarkdownReader, PromptReader, SqliteReader};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let reader: Box<dyn PromptReader> = match args.iter().position(|a| a == "--db") {
        Some(i) => Box::new(SqliteReader { file: PathBuf::from(args.get(i + 1).expect("--db needs a file")) }),
        None => Box::new(MarkdownReader { folder: PathBuf::from("engines") }),
    };
    let inference: Arc<dyn Inference> = match std::env::var("DRY_MODEL").as_deref() {
        Ok("scripted") => Arc::new(Scripted::counting(8, 700)),
        _ => Arc::new(ChatInference::from_env()),
    };
    let kernel = Kernel::new(reader, Box::new(MarkdownHistory { folder: PathBuf::from("history") }), inference, PathBuf::from("state"));
    let unkernel = PathBuf::from(std::env::var("DRY_UNKERNEL").unwrap_or("unkernel".into()));
    if !unkernel.join("tools.js").is_file() {
        println!("{}: no Linux machine's files there, so an instance's machine will not start", unkernel.display());
    }

    // The UI comes up from what was saved: a task that was going when the kernel stopped goes on.
    for name in kernel.resume().unwrap_or_else(|e| panic!("{e}")) {
        println!("{name}: going on with the task the history shows unfinished");
    }

    let router = Router::builder()
        .with(kernel.clone())
        .with(Unkernel(unkernel))
        .page(pages::dashboard)
        .page(pages::instance_page)
        .route(pages::new_instance)
        .route(pages::set_look)
        .route(pages::look_events)
        .route(pages::say)
        .route(pages::stop)
        .route(pages::events)
        .route(pages::healthz)
        .route(assets::theme_css)
        .route(assets::theme_picture)
        .route(assets::page_js)
        .route(assets::dry_wasm)
        .route(assets::font)
        .route(assets::unkernel)
        .build();
    let port = std::env::var("PORT").unwrap_or("8084".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await.unwrap_or_else(|e| panic!("{e}"));
    println!("dry (Topcoat) on http://127.0.0.1:{port}");
    // Told to stop: end the event streams, so the server's graceful stop has nothing to wait for.
    // A task that was going stays unfinished in its history and goes on at the next start.
    let stopping = async move {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
        kernel.close();
    };
    topcoat::serve_until(listener, router, stopping).await.unwrap();
}
