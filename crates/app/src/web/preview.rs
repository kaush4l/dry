//! preview.rs: the app an instance serves, live over its pane of the window.
//!
//! ```text
//!   Main draws ─► forget: no pane yet ─► the chat's pane, when it is drawn, says where it is (`here`)
//!   Stage draws, always after ─► laid ─► dryKernel.lay(id, folder, where, or nowhere) ─► unkernel/preview.mjs
//! ```
//!
//! The app shown is not trusted: it runs in a frame of its own origin, and what it can reach is
//! written at the top of `unkernel/preview.mjs`. The frame is over the whole canvas, so it is taken
//! away whenever its pane is not drawn, or the palette is over it.

use gpui::{AnyElement, App, Bounds, Global, IntoElement, Pixels, Styled, canvas};
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::Promise;

use super::said;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = dryKernel, js_name = show, catch)]
    fn show_in_page(id: &str, folder: &str, port: u16, path: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = lay, catch)]
    fn lay_in_page(id: &str, folder: &str, place: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = shown, catch)]
    fn shown_in_page(id: &str, folder: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = leave, catch)]
    fn leave_in_page(id: &str, folder: &str, address: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = download, catch)]
    fn download_from_page(id: &str, folder: &str, name: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = upload, catch)]
    fn upload_to_page(id: &str, folder: &str) -> Result<Promise, JsValue>;
}

/// What the preview shows (`shown` in `unkernel/tools.js`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Shown {
    pub port: Option<u16>,
    pub path: String,
    pub status: Option<u16>,
    pub errors: Vec<String>,
    /// The address of another site, whose link was pressed in the app.
    pub link: Option<String>,
}

/// Where a pane is, for the preview of what a folder of the instance `id` serves; `phone`: as wide as a
/// phone in it.
#[derive(Clone, PartialEq)]
pub struct Place {
    pub id: String,
    pub folder: String,
    pub bounds: Bounds<Pixels>,
    pub phone: bool,
}

/// The pane as it was last drawn, and where the frame was last laid.
#[derive(Default)]
struct Pane {
    drawn: Option<Place>,
    laid: Option<Place>,
}
impl Global for Pane {}

/// The window is drawn anew: no pane is there until it says so.
pub fn forget(cx: &mut App) {
    cx.default_global::<Pane>().drawn = None;
}

/// The pane of a folder of the instance `id`: the room it is given, which the frame fills.
pub fn here(id: String, folder: String, phone: bool) -> AnyElement {
    let place = move |bounds: Bounds<Pixels>, window: &mut gpui::Window, cx: &mut App| {
        // What is scrolled out of sight is not laid over what is there instead.
        let bounds = bounds.intersect(&window.content_mask().bounds);
        cx.default_global::<Pane>().drawn = Some(Place { id, folder, bounds, phone });
    };
    canvas(place, |_, _, _, _| {}).size_full().into_any_element()
}

/// The last thing the window draws: the frame is laid where the pane was, or put away.
pub fn laid(is_covered: bool) -> AnyElement {
    let lay = move |_: Bounds<Pixels>, _: &mut gpui::Window, cx: &mut App| {
        let pane = cx.default_global::<Pane>();
        let now = pane.drawn.clone().filter(|_| !is_covered);
        if now == pane.laid {
            return;
        }
        let before = std::mem::replace(&mut pane.laid, now.clone());
        // (The answers are let go: a frame that is not there yet is laid when the pane is next drawn.)
        if let Some(before) = before.filter(|before| now.as_ref().is_none_or(|now| (&now.id, &now.folder) != (&before.id, &before.folder))) {
            let _ = lay_in_page(&before.id, &before.folder, "null");
        }
        if let Some(Place { id, folder, bounds, phone }) = now {
            let [left, top, width, height] = [bounds.left(), bounds.top(), bounds.size.width, bounds.size.height].map(f32::from);
            let _ = lay_in_page(&id, &folder, &json!({ "left": left, "top": top, "width": width, "height": height, "phone": phone }).to_string());
        }
    };
    canvas(lay, |_, _, _, _| {}).absolute().size_0().into_any_element()
}

/// Lay the frame again at the next drawing, wherever it was laid: it is a new one.
fn lay_again(cx: &mut App) {
    cx.default_global::<Pane>().laid = None;
}

/// Open a page of what `folder` serves on `port`, or load it again. An error: why it is not shown.
pub async fn show(id: &str, folder: &str, port: u16, path: &str, cx: &mut gpui::AsyncApp) -> Result<(), String> {
    let asked = show_in_page(id, folder, port, path).map_err(|problem| said("the preview was not opened", &problem))?;
    let why = JsFuture::from(asked).await.map_err(|problem| said("the preview was not opened", &problem))?;
    cx.update(lay_again);
    match why.as_string().filter(|why| !why.is_empty()) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

pub async fn shown(id: &str, folder: &str) -> Option<Shown> {
    let answer = JsFuture::from(shown_in_page(id, folder).ok()?).await.ok()?;
    serde_json::from_str(&answer.as_string()?).ok()
}

/// Open that address in a new tab, or not (`None`): it is not offered again. Called from a press
/// on dry's own button, which shows the address: nothing else opens one for an app.
pub fn leave(id: &str, folder: &str, address: Option<&str>) {
    // (Refused only by a page with no kernel, which then shows no app.)
    let _ = leave_in_page(id, folder, address.unwrap_or_default());
}

/// The folder as `name.zip`, on the person's computer.
pub async fn download(id: &str, folder: &str, name: &str) -> Result<(), String> {
    let asked = download_from_page(id, folder, name).map_err(|problem| said("not downloaded", &problem))?;
    JsFuture::from(asked).await.map(|_| ()).map_err(|problem| said("not downloaded", &problem))
}

/// Files the person picks, put into the folder: how many. Called from a press, or the browser asks
/// for none.
pub fn upload(id: &str, folder: &str) -> impl Future<Output = Result<usize, String>> + 'static {
    let asked = upload_to_page(id, folder);
    async move {
        let asked = asked.map_err(|problem| said("not uploaded", &problem))?;
        let count = JsFuture::from(asked).await.map_err(|problem| said("not uploaded", &problem))?;
        Ok(count.as_string().and_then(|count| count.parse().ok()).unwrap_or_default())
    }
}
