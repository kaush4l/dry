//! canvas.rs: what the page's canvas shows, as pixels (`picture.rs`).

use futures_channel::oneshot;
use image::RgbaImage;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement};

/// The next frame the window draws, or nothing when it drew none. The browser calls whoever asked
/// for a frame in the order they asked, and the window asked first (it was told to draw again). The
/// canvas is read in that very call: once the browser has shown it, it reads as clear, and
/// whatever waits for a promise here wakes only after that.
pub async fn next_frame() -> Result<Option<RgbaImage>, String> {
    let page = web_sys::window().ok_or("there is no page to look at")?;
    let document = page.document().ok_or("there is no page to look at")?;
    // A browser gives a tab nobody sees no frames, so this would wait for ever.
    if document.hidden() {
        return Err("the app's tab is in the background, where a browser draws nothing. The person can show it.".to_string());
    }
    let (give, given) = oneshot::channel();
    let look = Closure::once_into_js(move || {
        // Nobody waits any more when the page of the app was closed meanwhile.
        let _ = give.send(read(&document));
    });
    page.request_animation_frame(look.unchecked_ref()).map_err(|why| said(&why))?;
    let frame = given.await.map_err(|_| "the page gave no frame".to_string())?.map_err(|why| said(&why))?;
    // A canvas not drawn in this frame reads as clear all over.
    Ok(frame.pixels().any(|pixel| pixel.0[3] != 0).then_some(frame))
}

fn said(why: &wasm_bindgen::JsValue) -> String {
    format!("the page's canvas could not be read: {why:?}")
}

fn read(document: &Document) -> Result<RgbaImage, wasm_bindgen::JsValue> {
    let shown: HtmlCanvasElement = document.query_selector("body > canvas")?.ok_or("no canvas")?.dyn_into()?;
    let copy: HtmlCanvasElement = document.create_element("canvas")?.dyn_into()?;
    let (width, height) = (shown.width(), shown.height());
    copy.set_width(width);
    copy.set_height(height);
    let drawing: CanvasRenderingContext2d = copy.get_context("2d")?.ok_or("no drawing")?.dyn_into()?;
    drawing.draw_image_with_html_canvas_element(&shown, 0., 0.)?;
    let pixels = drawing.get_image_data(0., 0., f64::from(width), f64::from(height))?.data().0;
    RgbaImage::from_raw(width, height, pixels).ok_or_else(|| "not a picture".into())
}
