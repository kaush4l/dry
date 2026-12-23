//! kept_key.rs: a model's key in the system's own store of passwords, when the person asks for that:
//! on a Mac the keychain, reached through GPUI. Never in a browser page (`connect.rs` says why).

use chat::Settings;
use dry_core::ui::word;
use engine::inference::key::Key;
use gpui::Context;

use super::connect::{Connect, Held, NowSet};
use super::ink::language;

/// The name a server's key is kept under. It has the address in it, so a key is only ever found for
/// the server it was typed for.
fn kept_as(base: &str) -> String {
    format!("dry: {base}")
}

pub fn forget(base: &str, cx: &mut Context<Connect>) {
    // One that was never kept cannot be deleted, and nothing is wrong then.
    cx.delete_credentials(&kept_as(base)).detach();
}

/// The key that was kept, when the settings say there is one: read once, as the card is made. Not
/// while the pages are only measured (`dry --check`): the system may put a question up for it.
pub fn read(kept: &Settings, cx: &mut Context<Connect>) {
    if !kept.needs_key || kept.key.is_set() || cx.has_global::<crate::view::Probe>() {
        return;
    }
    let reading = cx.read_credentials(&kept_as(&kept.base));
    let base = kept.base.clone();
    cx.spawn(async move |card, cx| {
        // None, or not given by the system: the card asks for it again.
        let Ok(Some((_, bytes))) = reading.await else { return };
        let Some(key) = String::from_utf8(bytes).ok().and_then(|text| Key::of(&text).ok()).filter(Key::is_set) else { return };
        // The card is gone only when the window is.
        let _ = card.update(cx, |card, cx| {
            if card.settings.base != base || card.settings.key.is_set() {
                return;
            }
            (card.settings.key, card.asked.key) = (key.clone(), key.clone());
            (card.keeps_key, card.empties_key) = (true, true);
            cx.set_global(Held { base, key });
            cx.emit(NowSet(card.settings.clone()));
            cx.notify();
        });
    })
    .detach();
}

/// Keep the key that is held, or let go of a kept one, as the card's box is ticked or not.
pub fn keep_or_not(card: &mut Connect, cx: &mut Context<Connect>) {
    let Settings { base, key, .. } = &card.settings;
    if !key.is_set() {
        return;
    }
    if !card.keeps_key {
        return forget(base, cx);
    }
    let writing = cx.write_credentials(&kept_as(base), "dry", key.secret().as_bytes());
    cx.spawn(async move |card, cx| {
        if writing.await.is_ok() {
            return;
        }
        // It is held in memory all the same, and the card says so.
        let _ = card.update(cx, |card, cx| {
            card.keeps_key = false;
            card.problem = Some(language(cx).say(word::CONNECT_KEY_NOT_KEPT).into());
            cx.notify();
        });
    })
    .detach();
}
