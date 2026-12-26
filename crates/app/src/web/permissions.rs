//! What the browser holds of what this page may do. It is asked for with `navigator.permissions` and
//! `navigator.storage`, which put no question to the person, and answers a moment later: what it said last
//! is kept here. A browser that does not tell a page is said to be one.

use std::cell::Cell;

use dry_core::ui::{Language, Word, word};
use dry_core::voice::{Can, Listener as _};
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::js_sys::{Function, Object, Reflect};
use web_sys::{PermissionState, PermissionStatus};

use super::listener;
use crate::host::{Held, Permission};

thread_local! {
    /// The microphone, as the browser said last; none while it did not say, or does not tell.
    static MICROPHONE: Cell<Option<PermissionState>> = const { Cell::new(None) };
    /// Whether it keeps the page's storage when the disk runs short.
    static KEPT: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn held(permission: Permission, language: &Language) -> Held {
    match permission {
        // The page uses the microphone for the browser's recogniser alone, so without one it asks for neither.
        Permission::Microphone | Permission::Recognition => match listener::Page::default().can("") {
            Can::NotHere(why) if permission == Permission::Recognition || why == dry_core::voice::Why::NotTrusted => Held::NotHere(why.said(language)),
            Can::NotHere(_) => Held::NotHere(language.say(word::PERMISSIONS_MICROPHONE_UNUSED).to_string()),
            can => match (MICROPHONE.get(), can) {
                (Some(PermissionState::Denied), _) => Held::Refused,
                (Some(PermissionState::Granted), _) | (None, Can::Ready) => Held::Given,
                (Some(_), _) => Held::NotAsked,
                (None, _) => Held::NotTold,
            },
        },
        // (`phone.js` has them, with what the browser and the computer say of them.)
        Permission::Notices => match notices("stands").and_then(|stands| stands.as_string()).as_deref() {
            Some("on") => Held::Given,
            Some("off") => Held::NotAsked,
            Some("refused") => Held::Refused,
            Some("cannot") => Held::NotHere(language.say(word::PERMISSIONS_NOTICES_IN_A_TAB).to_string()),
            _ => Held::NotHere(language.say(word::PERMISSIONS_NOTICES_NOT_PAIRED).to_string()),
        },
        Permission::KeptStorage => match KEPT.get() {
            Some(true) => Held::Given,
            Some(false) | None => Held::NotAsked,
        },
    }
}

/// What `phone.js` does under this name with the notices of this page.
fn notices(does: &str) -> Option<JsValue> {
    let of_it = Reflect::get(web_sys::window()?.as_ref(), &"dryNotices".into()).ok()?;
    Reflect::get(&of_it, &does.into()).ok()?.dyn_into::<Function>().ok()?.call0(&JsValue::NULL).ok()
}

/// Have the browser say again how it is.
pub fn look_at_permissions() {
    spawn_local(async {
        if let Ok(state) = microphone().await {
            MICROPHONE.set(Some(state));
        }
        KEPT.set(kept().await);
    });
}

async fn microphone() -> Result<PermissionState, JsValue> {
    let window = web_sys::window().ok_or(JsValue::NULL)?;
    let what = Object::new();
    Reflect::set(&what, &"name".into(), &"microphone".into())?;
    // (A browser without `permissions`, or that knows no `microphone`, fails here.)
    let status: PermissionStatus = JsFuture::from(window.navigator().permissions()?.query(&what)?).await?.unchecked_into();
    Ok(status.state())
}

async fn kept() -> Option<bool> {
    let asked = web_sys::window()?.navigator().storage().persisted().ok()?;
    JsFuture::from(asked).await.ok()?.as_bool()
}

/// The browser's own question. Its answer is read at the next look.
pub fn ask_for(permission: Permission) -> Result<(), String> {
    match permission {
        Permission::Microphone | Permission::Recognition => spawn_local(async {
            // It is opened to be asked for, and closed at once: nothing is heard.
            match listener::opened().await {
                Ok(stream) => {
                    listener::close(&stream);
                    listener::is_allowed();
                }
                Err(problem) if listener::name_of(&problem) == "NotAllowedError" => MICROPHONE.set(Some(PermissionState::Denied)),
                Err(_) => {}
            }
            look_at_permissions();
        }),
        Permission::KeptStorage => super::ask_to_keep_storage(),
        // (Its strip asks: a browser lets a page ask only right after a press on the page itself.)
        Permission::Notices => drop(notices("open")),
    }
    Ok(())
}

/// A page opens no settings of the browser's: where they are is said in words (`who_gives`). The notices are
/// turned off in the page itself.
pub fn settings_button(permission: Permission) -> Option<Word> {
    (permission == Permission::Notices && notices("stands").is_some_and(|stands| stands == "on")).then_some(word::PERMISSIONS_TURN_OFF)
}

pub fn open_settings_of(permission: Permission) -> Result<(), String> {
    match permission {
        Permission::Notices => notices("open").map(drop).ok_or_else(|| "this page has no notices".to_string()),
        _ => Err("a page cannot open the browser's settings: they are beside its address".to_string()),
    }
}

pub fn who_gives(permission: Permission) -> Option<Word> {
    Some(if permission == Permission::Notices { word::PERMISSIONS_NOTICES_GIVEN } else { word::PERMISSIONS_BROWSER_GIVES })
}
