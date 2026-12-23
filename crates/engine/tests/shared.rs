//! The database a browser's tabs share, in a real browser:
//! `cargo test -p engine --test shared --target wasm32-unknown-unknown`
#![cfg(target_family = "wasm")]

use engine::store::sqlite::shared::{prepare, settled};
use engine::{Message, Role, Sqlite, Store};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

/// Stands in for what the browser does by itself: closes the connections it gave, or removes the data.
#[wasm_bindgen(inline_js = "
const given = [];
const open = IDBFactory.prototype.open;
IDBFactory.prototype.open = function (...asked) {
  const request = open.apply(this, asked);
  request.addEventListener('success', () => given.push(request.result));
  return request;
};
export const drop_connections = () => given.splice(0).forEach((database) => database.close());
export const remove_data = (name) => new Promise((done, failed) => {
  localStorage.clear();
  const request = indexedDB.deleteDatabase(name);
  request.onsuccess = () => done();
  request.onblocked = () => failed(new Error('a page still has it open'));
});
")]
extern "C" {
    fn drop_connections();
    #[wasm_bindgen(catch)]
    async fn remove_data(name: &str) -> Result<JsValue, JsValue>;
}

fn say(name: &str, words: &str) {
    Sqlite::open(name).unwrap().append("chat", &[Message::now(Role::Person, words)]).unwrap();
}

/// What a tab opened now finds.
async fn found(name: &str) -> Vec<String> {
    prepare(name).await.unwrap();
    let store = Sqlite::open(name).unwrap();
    assert_eq!(store.checked().unwrap(), "ok");
    store.messages("chat").unwrap().into_iter().map(|message| message.words).collect()
}

#[wasm_bindgen_test]
async fn a_connection_the_browser_closed_is_opened_again_for_the_next_change() {
    prepare("lost.db").await.unwrap();
    say("lost.db", "before");
    settled().await.unwrap();
    drop_connections();
    say("lost.db", "after");
    settled().await.unwrap();
    assert_eq!(found("lost.db").await, ["before", "after"]);
}

#[wasm_bindgen_test]
async fn data_the_person_had_the_browser_remove_stays_removed_and_what_follows_is_kept() {
    prepare("removed.db").await.unwrap();
    say("removed.db", "before");
    settled().await.unwrap();
    say("removed.db", "again");
    settled().await.unwrap();
    remove_data("dry-chat-db/removed.db").await.unwrap();
    say("removed.db", "after");
    settled().await.unwrap();
    assert_eq!(found("removed.db").await, ["after"]);
}
