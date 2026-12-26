//! `phone.js` as it ships, over stand-ins for the browser and the computer: what it asks of either, and what stands
//! in its strip. Its words are the app's own (`connect::phones_words`).

use dry_core::ui::LANGUAGES;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::{Array, Function, Promise};
use wasm_bindgen_test::wasm_bindgen_test;

use super::connect::phones_words;

const PHONE: &str = include_str!("../../phone.js");

/// Runs `code` as the script it is, with names of its own for what it finds on a page: nothing of this page changes.
const TRIAL: &str = r#"
  const asked = [], opened = [], kept = new Map(), its = {};
  let address = null;
  const bar = document.createElement("div");
  document.body.append(bar);
  const page = { createElement: (tag) => document.createElement(tag), getElementById: () => bar, get activeElement() { return document.activeElement; } };
  const Notification = { permission: options.permission ?? "granted", requestPermission: async () => (Notification.permission = "granted") };
  const made = () => ({ options: { applicationServerKey: new Uint8Array([1]).buffer }, toJSON: () => ({ endpoint: "E", keys: { p256dh: "p", auth: "a" } }), unsubscribe: async () => { asked.push("given up"); address = null; } });
  const worker = { pushManager: { getSubscription: async () => address, subscribe: async () => (address = made()) } };
  const serviceWorker = { register: async () => { if (options.unknown) throw new Error("An SSL certificate error"); }, ready: Promise.resolve(worker), getRegistration: async () => worker, addEventListener: (_, hears) => (its.hears = hears) };
  const fetch = async (path, init = {}) => {
    if (path !== "/v1/hello") asked.push(`${init.method} ${path} by ${init.headers.authorization.slice(7)}`);
    return { ok: true, json: async () => (path === "/v1/push" ? { key: "AQ" } : { protocol: 1, name: "Den" }) };
  };
  const location = { hash: "", pathname: "/", search: "" };
  const localStorage = { getItem: (name) => kept.get(name) ?? null, setItem: (name, value) => kept.set(name, value) };
  const window = { Notification, PushManager: 1, dry: { call: async (tool, given) => opened.push(`${tool} ${given}`) } };
  new Function("window", "document", "navigator", "Notification", "fetch", "location", "history", "localStorage", code)(window, page, { serviceWorker }, Notification, fetch, location, {}, localStorage);
  const wait = (long) => new Promise((done) => setTimeout(done, long));
  const press = async (name) => { [...bar.querySelectorAll("button")].find((one) => one.textContent === name).click(); await wait(50); };
  const strip = () => bar.style.display === "flex" ? bar.textContent : "";
  const said = [];
  await steps({ window, asked, opened, bar, location, its, wait, press, strip, said, en, es });
  bar.remove();
  return said.map(String);
"#;

async fn trial(options: &str, steps: &str) -> Vec<String> {
    let code = format!("return (async () => {{ const options = {options}; const steps = async ({{ window, asked, opened, bar, location, its, wait, press, strip, said, en, es }}) => {{ {steps} }}; {TRIAL} }})()");
    let run = Function::new_with_args("code, en, es", &code);
    let spanish = LANGUAGES.iter().find(|language| language.code == "es").expect("Spanish ships");
    let words = |language| JsValue::from_str(&phones_words(language));
    let came = run.call3(&JsValue::NULL, &PHONE.into(), &words(&LANGUAGES[0]), &words(spanish)).expect("it runs");
    let said = JsFuture::from(Promise::from(came)).await.expect("no step fails");
    Array::from(&said).iter().map(|one| one.as_string().expect("words")).collect()
}

#[wasm_bindgen_test]
async fn the_computer_is_told_when_a_page_is_paired_no_more_or_its_notices_are_turned_off() {
    let said = trial(
        "{}",
        r#"
        window.dryPaired("tok", en); await wait(50);
        said.push(asked.splice(0), window.dryNotices.stands());
        window.dryNotices.open(); await press("Turn off");
        said.push(asked.splice(0), window.dryNotices.stands());
        window.dryNotices.open(); await wait(20); await press("Turn on");
        said.push(asked.splice(0), window.dryNotices.stands());
        window.dryPaired(null, en); await wait(50);
        said.push(asked.splice(0), window.dryNotices.stands());
        "#,
    )
    .await;
    let (on, off) = ("GET /v1/push by tok,POST /v1/push by tok", "POST /v1/push/off by tok,given up");
    let same = |came: &str, wants: &str| {
        let sorted = |words: &str| {
            let mut every: Vec<String> = words.split(',').map(str::to_string).collect();
            every.sort();
            every
        };
        assert_eq!(sorted(came), sorted(wants));
    };
    [(0, on), (2, off), (4, on), (6, off)].into_iter().for_each(|(at, wants)| same(&said[at], wants));
    assert_eq!([&said[1], &said[3], &said[5], &said[7]], ["on", "off", "on", "not-paired"]);
}

#[wasm_bindgen_test]
async fn a_code_is_taken_as_it_is_shown_and_what_is_none_is_said() {
    let said = trial(
        "{}",
        r##"
        window.dryPaired(null, en); await wait(1700);
        for (const typed of ["U4T-448", "abc 234", "https://den.example/#pair=ABC-234", "??"]) {
          location.hash = ""; bar.querySelector("input").value = typed; await press("Pair"); said.push(location.hash);
        }
        said.push(strip());
        // (A reload of the app's own changes nothing; why a code was not taken is said.)
        window.dryPaired(null, en); said.push(bar.querySelector("input").value);
        bar.querySelector("input").value = "ABC234"; await press("Pair");
        window.dryPaired(null, en, "The code is another one now."); said.push(strip());
        "##,
    )
    .await;
    assert_eq!(said[..4], ["pair=U4T448", "pair=ABC234", "pair=ABC234", ""]);
    assert!(said[4].contains("That is no code."), "{}", said[4]);
    assert_eq!(said[5], "??");
    assert!(said[6].contains("The code is another one now.") && !said[6].contains("That is no code."), "{}", said[6]);
}

#[wasm_bindgen_test]
async fn the_strip_speaks_the_language_of_the_app_and_says_what_a_notice_shows() {
    let said = trial(
        r#"{ permission: "default" }"#,
        r#"
        window.dryPaired("tok", en); await wait(50); said.push(strip());
        window.dryPaired("tok", es); said.push(strip(), bar.getAttribute("aria-label"));
        await press("Activar"); said.push(strip(), asked);
        "#,
    )
    .await;
    assert!(said[0].contains("on Den needs you") && said[0].contains("on a locked screen too"), "{}", said[0]);
    assert!(said[1].starts_with("¿Recibir avisos") && said[1].contains("Ahora no") && !said[1].contains("Not now"), "{}", said[1]);
    assert_eq!(said[2..], ["Este dispositivo", "", "GET /v1/push by tok,POST /v1/push by tok"]);
}

#[wasm_bindgen_test]
async fn nothing_is_asked_where_the_browser_would_take_no_notice() {
    let said = trial(r#"{ permission: "default", unknown: true }"#, r#"window.dryPaired("tok", en); await wait(50); said.push(strip(), window.dryNotices.stands());"#).await;
    assert_eq!(said, ["", "cannot"]);
}

#[wasm_bindgen_test]
async fn a_pressed_notice_opens_the_instance_or_the_mission_it_was_about() {
    let said = trial("{}", r#"for (const open of ["helper-1", "mission:a-shop", "a b", "mission:"]) its.hears({ data: { open } }); await wait(20); said.push(...opened);"#).await;
    assert_eq!(said, [r#"set_preferences {"page":"instance","instance":"helper-1"}"#, r#"set_preferences {"page":"super-agent"}"#, r#"open_quest {"quest":"a-shop"}"#]);
}
