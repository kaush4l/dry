//! keys.rs: the keys the person typed, each for one server's address. They are in memory, and in the requests to
//! that address; in no file, no setting and no log. On a Mac one can be kept in the system's own store of
//! passwords, when the person asks for that. A browser page does not offer it: all the pages of one site share
//! its storage, and any of them could read it.
//!
//! A kept key is read when its model is first asked for, or picked, and not at the start for all of them.

use std::collections::{BTreeMap, BTreeSet};

use dry_core::models::Role;
use engine::inference::key::Key;
use gpui::{App, Global};

use super::Current;
use crate::chat::ink::Changed;

#[derive(Default)]
struct Keys {
    held: BTreeMap<String, Key>,
    /// The addresses the store of passwords was asked about.
    #[cfg(not(target_family = "wasm"))]
    read: BTreeSet<String>,
}
impl Global for Keys {}

/// The key held for this address; none is held for any other.
/// (That of the computer this page is paired with is what it is paired by.)
pub fn held(address: &str, cx: &App) -> Key {
    if let Some(key) = super::paired::key(address, cx) {
        return key;
    }
    cx.try_global::<Keys>().and_then(|keys| keys.held.get(address)).cloned().unwrap_or_default()
}

/// Hold this key for its address, in place of the one before.
pub fn hold(address: &str, key: Key, cx: &mut App) {
    if key.is_set() {
        cx.default_global::<Keys>().held.insert(address.to_string(), key);
        cx.set_global(Changed);
    }
}

/// Whether a key can be kept here once the app is closed. (On a phone it was not tried, so it is not offered.)
pub const CAN_BE_KEPT: bool = cfg!(not(any(target_family = "wasm", target_os = "ios")));

/// The name a server's key is kept under. It has the address in it, so a key is only ever found for the server it
/// was typed for.
#[cfg(not(target_family = "wasm"))]
fn kept_as(address: &str) -> String {
    format!("dry: {address}")
}

/// Keep the key held for this address in the store of passwords; `refused` when it did not take it.
#[cfg(not(target_family = "wasm"))]
pub fn keep(address: &str, cx: &mut App, refused: impl FnOnce(&mut App) + 'static) {
    let key = held(address, cx);
    if !key.is_set() {
        return;
    }
    let writing = cx.write_credentials(&kept_as(address), "dry", key.secret().as_bytes());
    cx.spawn(async move |cx| {
        if writing.await.is_err() {
            cx.update(refused);
        }
    })
    .detach();
}
#[cfg(target_family = "wasm")]
pub fn keep(_: &str, _: &mut App, _: impl FnOnce(&mut App) + 'static) {}

/// Let go of what no model of the person's is reached at any more.
pub fn forget_the_unused(before: &Current, now: &Current, cx: &mut App) {
    let asked = |current: &Current| current.endpoints.values().filter(|one| one.asks_key).map(|one| one.address.clone()).collect::<BTreeSet<_>>();
    for address in asked(before).difference(&asked(now)) {
        cx.default_global::<Keys>().held.remove(address);
        // (One that was never kept cannot be deleted, and nothing is wrong then.)
        #[cfg(not(target_family = "wasm"))]
        if !cx.has_global::<crate::view::Probe>() {
            cx.delete_credentials(&kept_as(address)).detach();
        }
    }
}

/// Read the kept key of who thinks, and of these pinned ones, where it is not at hand yet: each once.
pub fn read_for(current: &Current, pinned: &[String], cx: &mut App) {
    for name in std::iter::once(&current.picked(Role::Think).id).chain(pinned) {
        if let Some(address) = current.endpoint(name).filter(|endpoint| endpoint.asks_key).map(|endpoint| endpoint.address.clone()) {
            read(address, cx);
        }
    }
}

/// Not while the pages are only measured (`dry --check`): the system may put a question up for it.
#[cfg(not(target_family = "wasm"))]
fn read(address: String, cx: &mut App) {
    if held(&address, cx).is_set() || cx.has_global::<crate::view::Probe>() || !cx.default_global::<Keys>().read.insert(address.clone()) {
        return;
    }
    let reading = cx.read_credentials(&kept_as(&address));
    cx.spawn(async move |cx| {
        // None, or not given by the system: the person is asked for it again.
        let Ok(Some((_, bytes))) = reading.await else { return };
        let Some(key) = String::from_utf8(bytes).ok().and_then(|text| Key::of(&text).ok()) else { return };
        cx.update(|cx| {
            if !held(&address, cx).is_set() {
                hold(&address, key, cx);
            }
        });
    })
    .detach();
}
#[cfg(target_family = "wasm")]
fn read(_: String, _: &mut App) {}
