//! picked.rs: a picture the person picks from their files, in a browser: the browser's own window
//! for it, which gives the page the one file and nothing else.

use futures_channel::oneshot;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::js_sys::Uint8Array;
use web_sys::{Blob, HtmlInputElement};

/// Opens the window now, in the press that asks for it: a browser opens none later. What it gives
/// is waited for: the file's bytes. Closed without a pick, it never goes on, and is let go with
/// whoever waits for it.
pub fn picture() -> impl Future<Output = Result<Vec<u8>, String>> {
    let asked = ask();
    async move {
        let file = picked(asked).await.map_err(|why| format!("the picture could not be picked: {why:?}"))?;
        let read = JsFuture::from(file.array_buffer()).await.map_err(|why| format!("the picture could not be read: {why:?}"))?;
        Ok(Uint8Array::new(&read).to_vec())
    }
}

type Asked = Result<(HtmlInputElement, oneshot::Receiver<()>), JsValue>;

fn ask() -> Asked {
    let document = web_sys::window().and_then(|page| page.document()).ok_or("there is no page")?;
    let input: HtmlInputElement = document.create_element("input")?.dyn_into()?;
    input.set_type("file");
    input.set_accept("image/jpeg,image/png");
    let (give, given) = oneshot::channel();
    let picked = Closure::once_into_js(move || {
        // Nobody waits any more when the page of the app was closed meanwhile.
        let _ = give.send(());
    });
    input.set_onchange(Some(picked.unchecked_ref()));
    input.click();
    Ok((input, given))
}

async fn picked(asked: Asked) -> Result<Blob, JsValue> {
    let (input, given) = asked?;
    given.await.map_err(|_| "the window was closed")?;
    let file = input.files().and_then(|files| files.get(0)).ok_or("no file was picked")?;
    Ok(file.into())
}
