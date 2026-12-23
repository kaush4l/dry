//! The files a page loads besides its HTML.
//!
//!   GET /theme.css               the shown theme's tokens as CSS variables (look.rs)
//!   GET /themes/{at}/{file}      a theme's picture, compiled into this program by dry_core
//!   GET /page.js                 the page's script: pets, the look's changes, the machines
//!   GET /dry.wasm                dry_core for the browser: the pets' life and the terminal screen
//!   GET /fonts/{file}            the fonts dry's Mac app draws with, compiled in as it has them
//!   GET /unkernel/{*path}        the Linux machine's files (kernel, glue, Alpine image), from the
//!                                folder beside this program, as the Mac app keeps them beside its own

use std::path::PathBuf;
use std::sync::Arc;

use futures_util::TryStreamExt;
use topcoat::{
    Error, Result,
    context::{Cx, context},
    router::{Body, response::IntoResponse, content::Wasm, error::not_found, header, path_param, path_param_segments, route},
};

use crate::kernel::Kernel;
use crate::look;

/// Where the Linux machine's files are.
pub struct Unkernel(pub PathBuf);

const PAGE_JS: &str = include_str!("page.js");
const WASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dry.wasm"));
const FONTS: &[(&str, &[u8])] = &[
    ("amarante.ttf", include_bytes!("../../../fonts/amarante/Amarante-Regular.ttf")),
    ("mono.ttf", include_bytes!("../../../fonts/jetbrains-mono/JetBrainsMono-Regular.ttf")),
    ("mono-bold.ttf", include_bytes!("../../../fonts/jetbrains-mono/JetBrainsMono-Bold.ttf")),
    ("mono-more.ttf", include_bytes!("../../../fonts/dejavu-sans-mono/DejaVuSansMono.ttf")),
];

path_param!(at);
path_param!(file);

#[route(GET "/theme.css")]
pub async fn theme_css(cx: &Cx) -> Result<impl IntoResponse> {
    let css = context::<Arc<Kernel>>(cx).look().css();
    Ok(([(header::CONTENT_TYPE, "text/css"), (header::CACHE_CONTROL, "no-store")], css))
}

#[route(GET "/themes/{at}/{file}")]
pub async fn theme_picture(cx: &Cx) -> Result<impl IntoResponse> {
    let at: usize = at(cx).parse().map_err(|_| Error::from(not_found()))?;
    let (bytes, kind) = look::picture(at, file(cx)).ok_or_else(|| Error::from(not_found()))?;
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "max-age=86400")], bytes))
}

#[route(GET "/page.js")]
pub async fn page_js(cx: &Cx) -> Result<impl IntoResponse> {
    Ok(([(header::CONTENT_TYPE, "text/javascript")], PAGE_JS))
}

#[route(GET "/dry.wasm")]
pub async fn dry_wasm(cx: &Cx) -> Result<Wasm<&'static [u8]>> {
    Ok(Wasm(WASM))
}

#[route(GET "/fonts/{file}")]
pub async fn font(cx: &Cx) -> Result<impl IntoResponse> {
    let (_, bytes) = FONTS.iter().find(|(name, _)| *name == file(cx)).ok_or_else(|| Error::from(not_found()))?;
    Ok(([(header::CONTENT_TYPE, "font/ttf"), (header::CACHE_CONTROL, "max-age=86400")], *bytes))
}

/// A file of the machine's, sent as it is read: the kernel alone is 12 MB, and is not held here.
#[route(GET "/unkernel/{*path}")]
pub async fn unkernel(cx: &Cx) -> Result<impl IntoResponse> {
    let segments: Vec<&str> = path_param_segments(cx, "path").collect();
    // Only plain names: no way up and out of the folder, no hidden files.
    if segments.iter().any(|s| s.is_empty() || s.starts_with('.') || s.contains('\\')) {
        return Err(not_found().into());
    }
    let path = segments.iter().fold(context::<Unkernel>(cx).0.clone(), |path, s| path.join(s));
    let file = tokio::fs::File::open(&path).await.map_err(|_| Error::from(not_found()))?;
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some("js" | "mjs") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("md" | "txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    let frames = tokio_util::io::ReaderStream::new(file).map_ok(http_body::Frame::data);
    let body = Body::new(http_body_util::StreamBody::new(frames));
    Ok(([(header::CONTENT_TYPE, kind)], body))
}
