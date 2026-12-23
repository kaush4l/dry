//! The loop on a preview of the page's own, in a real browser: `cargo test --target wasm32-unknown-unknown`.

use hands::looped::work;
use hands::{Action, Body, End, Sight, Soon, run};
use hands_browser::{Preview, session};
use js_sys::Promise;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::*;
use web_sys::HtmlIFrameElement;

wasm_bindgen_test_configure!(run_in_browser);

async fn preview(attribute: &str, page: &str) -> HtmlIFrameElement {
    let document = web_sys::window().unwrap().document().unwrap();
    let frame: HtmlIFrameElement = document.create_element("iframe").unwrap().unchecked_into();
    frame.set_attribute("width", "400").unwrap();
    frame.set_attribute("height", "300").unwrap();
    let loaded = Promise::new(&mut |done, _| frame.add_event_listener_with_callback("load", &done).unwrap());
    frame.set_attribute(attribute, page).unwrap();
    document.body().unwrap().append_child(&frame).unwrap();
    JsFuture::from(loaded).await.unwrap();
    frame
}

/// The number the element of this role and name has in the words the model is given.
fn number(words: &str, element: &str) -> String {
    let line = words.lines().find(|line| line.contains(element)).unwrap_or_else(|| panic!("no {element} in {words}"));
    line.split(' ').next().unwrap().to_string()
}

#[wasm_bindgen_test]
async fn it_types_hello_and_saves_in_the_pages_own_preview() {
    let frame = preview("srcdoc", include_str!("../sample.html")).await;
    let mut turn = 0;
    let mut mind = |words: String, _: Option<String>| -> Soon<'static, Result<String, String>> {
        turn += 1;
        let answer = match turn {
            1 => format!(r#"{{"do": "click", "element": {}}}"#, number(&words, "text field \"Name\"")),
            2 => r#"{"do": "type", "words": "hello"}"#.to_string(),
            3 => format!(r#"{{"do": "click", "element": {}}}"#, number(&words, "button \"Save\"")),
            _ => format!(r#"{{"do": "done", "say": "{}"}}"#, if words.contains("saved hello") { "saved" } else { "not saved" }),
        };
        Box::pin(async move { Ok(answer) })
    };
    let end = run(&mut Preview(frame), &mut mind, "save hello", Sight::Elements, &mut session()).await;
    assert_eq!(end, End::Said("saved".into()));
}

#[wasm_bindgen_test]
async fn a_password_field_in_the_preview_is_left_alone() {
    let frame = preview("srcdoc", include_str!("../sample.html")).await;
    let mut hands = Preview(frame);
    let seen = hands.see().await.unwrap();
    let secret = seen.elements.iter().find(|element| element.is_secret).unwrap().number;
    let action = Action::read(&format!(r#"{{"do": "click", "element": {secret}}}"#)).unwrap();
    assert!(work(&mut hands, &session(), &action, &seen).await.unwrap_err().contains("password"));
}

#[wasm_bindgen_test]
async fn a_page_of_another_site_can_be_neither_read_nor_pressed() {
    let frame = preview("src", "data:text/html,<button>Other</button>").await;
    assert!(Preview(frame).see().await.unwrap_err().contains("another site"));
}
