//! Where a browser keeps the chat's data, in a real browser:
//! `cargo test -p chat --test browser --target wasm32-unknown-unknown`
#![cfg(target_family = "wasm")]

use engine::{Message, Role};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// A browser whose database takes nothing (`is_full`), as with a full disk.
#[wasm_bindgen(inline_js = "
const put = IDBObjectStore.prototype.put;
let is_full = false;
IDBObjectStore.prototype.put = function (...given) {
  if (is_full) throw new DOMException('no room', 'QuotaExceededError');
  return put.apply(this, given);
};
export const fill = (yes) => { is_full = yes; };
export const wait = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));
")]
extern "C" {
    fn fill(yes: bool);
    async fn wait(milliseconds: f64);
}

fn words() -> Vec<String> {
    chat::kept().messages("chat").unwrap().into_iter().map(|message| message.words).collect()
}

fn say(words: &str) {
    chat::kept().append("chat", &[Message::now(Role::Person, words)]).unwrap();
}

#[wasm_bindgen_test]
async fn the_data_is_said_to_be_in_the_database_only_once_the_browser_has_it() {
    let storage = web_sys::window().unwrap().local_storage().unwrap().unwrap();
    say("from before");
    assert_eq!(chat::place(), Ok(chat::Place::Markdown));

    fill(true);
    assert!(chat::prepare(None).await.is_err());
    assert_eq!(storage.get_item("dry-chat/store.md").unwrap(), None);
    assert_eq!(words(), ["from before"], "it is used where it still is");
    say("meanwhile");

    // The browser takes changes again: what was carried in vain is not kept after all.
    fill(false);
    wait(6000.0).await;

    chat::prepare(None).await.unwrap();
    assert_eq!(chat::place(), Ok(chat::Place::Sqlite));
    assert_eq!(words(), ["from before", "meanwhile"]);
}
