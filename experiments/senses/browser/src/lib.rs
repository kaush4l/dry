//! senses-browser: the channels as a page. Each row of the table, its state as the browser says it
//! now, a Try, and what came with its facts.

mod given;
mod media;
mod out;
mod page;

use channels::{Ask, Channel, Got, Host, Sense, State, TABLE, state_without};
use page::{document, now, said};
use wasm_bindgen::prelude::*;
use web_sys::Element;

/// The page's address with this after it says words silently: for a test at night.
const SILENT: &str = "?silent";

fn senses() -> Vec<Box<dyn Sense>> {
    let is_silent = page::window().location().search().is_ok_and(|search| search == SILENT);
    vec![
        Box::new(media::Screen),
        Box::new(media::Camera),
        Box::new(media::Film),
        Box::new(media::Microphone),
        Box::new(given::Pick),
        Box::new(given::Paste),
        Box::new(given::Place),
        Box::new(out::Copy),
        Box::new(out::Notice),
        Box::new(out::Speech(if is_silent { 0.0 } else { 1.0 })),
    ]
}

#[wasm_bindgen(start)]
pub async fn start() -> Result<(), JsValue> {
    let rows = document().get_element_by_id("rows").ok_or("the page has no place for the rows")?;
    let mut senses = senses();
    for channel in TABLE {
        let sense = senses.iter().position(|sense| sense.name() == channel.name).map(|at| senses.remove(at));
        let row = draw(channel, &rows)?;
        let Some(sense) = sense else {
            show_state(&row, &state_without(channel, Host::Browser))?;
            continue;
        };
        show_state(&row, &sense.state().await)?;
        let press = Closure::<dyn FnMut()>::new({
            // Rc: the row and the sense are shared with every press, and freed with the last.
            let shared = std::rc::Rc::new((row.clone(), sense));
            move || {
                let shared = shared.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Err(problem) = pressed(&shared.0, shared.1.as_ref()).await {
                        web_sys::console::error_1(&problem);
                    }
                });
            }
        });
        let button = add(&row, "button", "Try", "")?;
        button.add_event_listener_with_callback("click", press.as_ref().unchecked_ref())?;
        // The page keeps its buttons as long as it is open, and so their work.
        press.forget();
        add(&row, "div", "", "got")?;
    }
    document().body().ok_or("no body")?.set_attribute("data-ready", "yes")
}

async fn pressed(row: &Element, sense: &dyn Sense) -> Result<(), JsValue> {
    let shown = row.query_selector(".got")?.ok_or("the row has no place for what comes")?;
    shown.set_text_content(None);
    let is_sound = sense.name() == "microphone";
    if is_sound {
        add(&shown, "meter", "", "")?.set_id("meter");
    }
    let asked = now();
    let came = sense.run(&Ask::default()).await;
    let took = now() - asked;
    shown.set_text_content(None);
    match came {
        Ok(got) => show(&shown, &got.with("took", format!("{took:.0} ms")))?,
        Err(why) => {
            add(&shown, "p", &why, "refused")?;
        }
    }
    show_state(row, &sense.state().await)
}

fn draw(channel: &Channel, rows: &Element) -> Result<Element, JsValue> {
    let row = add(rows, "section", "", "row")?;
    row.set_attribute("data-name", channel.name)?;
    add(&row, "h2", channel.name, "")?;
    let about = add(&row, "div", "", "")?;
    add(&about, "div", channel.says, "")?;
    let how = channel.on(Host::Browser).map_or("", |works| works.how);
    add(&about, "div", &format!("{} · {how}", format!("{:?} · {:?}", channel.way, channel.kind).to_lowercase()), "quiet")?;
    add(&about, "div", "", "state")?;
    Ok(row)
}

fn show_state(row: &Element, state: &State) -> Result<(), JsValue> {
    let line = row.query_selector("[data-state], .state")?.ok_or("the row has no place for its state")?;
    let (word, why) = state.words();
    line.set_attribute("data-state", word)?;
    line.set_class_name(&word.replace(' ', "_"));
    line.set_text_content(Some(if why.is_empty() { word.to_string() } else { format!("{word}: {why}") }.as_str()));
    Ok(())
}

fn show(place: &Element, got: &Got) -> Result<(), JsValue> {
    let tag = match got.mime.split('/').next() {
        Some("image") => "img",
        Some("audio") => "audio",
        Some("video") => "video",
        _ => "",
    };
    if !tag.is_empty() {
        let shown = add(place, tag, "", "")?;
        shown.set_attribute("src", &got.address())?;
        shown.set_attribute("controls", "")?;
    }
    if !got.words.is_empty() {
        add(place, "p", &got.words, "words")?;
    }
    let facts: Vec<String> = got.facts.iter().map(|fact| format!("{} {}", fact.name, fact.value)).collect();
    add(place, "p", &facts.join(" · "), "quiet facts")?;
    Ok(())
}

fn add(to: &Element, tag: &str, words: &str, class: &str) -> Result<Element, JsValue> {
    let made = document().create_element(tag).map_err(|problem| JsValue::from(said(problem)))?;
    if !words.is_empty() {
        made.set_text_content(Some(words));
    }
    if !class.is_empty() {
        made.set_class_name(class);
    }
    to.append_child(&made)?;
    Ok(made)
}
