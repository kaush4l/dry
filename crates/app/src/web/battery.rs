//! What a page can know of the system's low power mode: nothing, by name.
//! A browser that tells its battery (`navigator.getBattery`; Chrome does,
//! Safari and Firefox do not) lets the page work it out: running on the
//! battery, with a fifth of it left or less, which is when a phone and a
//! computer offer the mode themselves.

use gpui::{App, Global};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::{Function, Promise, Reflect};

/// How full the battery is, 0 to 1, when power begins to be saved.
const LOW: f64 = 0.2;

/// Whether the battery is low, as last heard; not there, nobody knows.
struct Low(bool);

impl Global for Low {}

/// Whether power is to be saved, as far as this browser tells.
pub fn is_low(cx: &App) -> bool {
    cx.try_global::<Low>().is_some_and(|low| low.0)
}

/// Listen to the battery for as long as the page is open, in a browser that
/// has one to tell of. One that has not is no mistake, so nothing is said.
pub fn follow(cx: &mut App) {
    let Some(asked) = web_sys::window().and_then(|window| ask(&window.navigator().into())) else { return };
    cx.spawn(async move |cx| {
        let Ok(battery) = JsFuture::from(asked).await else { return };
        cx.update(|cx| cx.set_global(Low(read(&battery))));
        for event in ["levelchange", "chargingchange"] {
            let (app, battery_now) = (cx.clone(), battery.clone());
            let heard = Closure::<dyn FnMut()>::new(move || {
                // Drawn again, so what moves is told.
                app.update(|cx| {
                    cx.set_global(Low(read(&battery_now)));
                    cx.refresh_windows();
                });
            });
            if let Some(target) = battery.dyn_ref::<web_sys::EventTarget>() {
                let _ = target.add_event_listener_with_callback(event, heard.as_ref().unchecked_ref());
            }
            // Kept by the browser until the page closes.
            heard.forget();
        }
    })
    .detach();
}

fn ask(navigator: &JsValue) -> Option<Promise> {
    let get: Function = Reflect::get(navigator, &"getBattery".into()).ok()?.dyn_into().ok()?;
    get.call0(navigator).ok()?.dyn_into().ok()
}

fn read(battery: &JsValue) -> bool {
    let level = Reflect::get(battery, &"level".into()).ok().and_then(|level| level.as_f64());
    let charging = Reflect::get(battery, &"charging".into()).ok().and_then(|charging| charging.as_bool());
    level.is_some_and(|level| level <= LOW) && charging == Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    fn a_low_battery_saves_power_unless_it_is_charging() {
        let battery = |level: f64, charging: bool| {
            let battery = wasm_bindgen_futures::js_sys::Object::new();
            Reflect::set(&battery, &"level".into(), &level.into()).unwrap();
            Reflect::set(&battery, &"charging".into(), &charging.into()).unwrap();
            read(&battery)
        };
        assert_eq!([battery(0.2, false), battery(0.2, true), battery(0.5, false)], [true, false, false]);
        assert!(!read(&JsValue::NULL), "a browser that tells nothing");
    }
}
