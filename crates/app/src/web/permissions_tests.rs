//! What the browser says of the microphone and the storage, over stand-ins for both: whatever it says, or
//! when it says nothing, the page is told what is so, and nobody is asked until they press.

use dry_core::ui::LANGUAGES;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::{Promise, eval};
use wasm_bindgen_test::wasm_bindgen_test;

use super::permissions::{ask_for, held, look_at_permissions};
use crate::host::{Held, Permission};

const STAND_INS: &str = r#"
  window.wasAsked = 0;
  window.SpeechRecognition ??= class {};
  Object.defineProperty(navigator, "permissions", { configurable: true, value: { query: async ({ name }) => {
    if (window.tells !== undefined && name === "microphone") return { state: window.tells };
    throw new TypeError("not known");
  } } });
  // (The rest of the storage stays: the other tests of this page keep files in it.)
  navigator.storage.persisted = async () => !!window.isKept;
  navigator.storage.persist = async () => { window.isKept = true; return true; };
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: { getUserMedia: async () => {
    window.wasAsked += 1; window.tells = "denied"; throw new DOMException("no", "NotAllowedError");
  } } });
"#;

async fn after(code: &str) -> (Held, Held) {
    eval(code).expect("the stand-ins run");
    look_at_permissions();
    let waited = Promise::new(&mut |done, _| {
        web_sys::window().expect("a page").set_timeout_with_callback_and_timeout_and_arguments_0(&done, 50).expect("a timer");
    });
    let _ = JsFuture::from(waited).await;
    (held(Permission::Microphone, &LANGUAGES[0]), held(Permission::KeptStorage, &LANGUAGES[0]))
}

#[wasm_bindgen_test]
async fn a_browser_is_believed_and_asks_only_after_a_press() {
    assert_eq!(after(STAND_INS).await.1, Held::NotAsked);
    assert_eq!(after("window.tells = 'prompt'").await.0, Held::NotAsked);
    assert_eq!(after("window.tells = 'granted'").await.0, Held::Given);
    assert_eq!(after("window.tells = 'prompt'").await.0, Held::NotAsked, "taken back meanwhile");
    assert_eq!(eval("wasAsked").unwrap().as_f64(), Some(0.), "to look asks nobody");
    ask_for(Permission::KeptStorage).unwrap();
    ask_for(Permission::Microphone).unwrap();
    assert_eq!(after("0").await, (Held::Refused, Held::Given));
    assert_eq!(eval("wasAsked").unwrap().as_f64(), Some(1.));
    assert!(matches!(held(Permission::Notices, &LANGUAGES[0]), Held::NotHere(why) if why.contains("tab's name")));
}
