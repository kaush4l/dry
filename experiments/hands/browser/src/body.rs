//! body.rs: eyes and hands on the preview: the `Body` of a page.

use hands::session::Stop;
use hands::{Body, Element, Frame, Key, Point, Rect, Seen, Soon, Step};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Event, EventInit, HtmlElement, HtmlIFrameElement, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, KeyboardEventInit, MouseEvent,
    MouseEventInit, PointerEvent, PointerEventInit,
};

use crate::{app, pause};

/// What a person could press, fill in or read.
const WORTH_READING: &str = "button, a[href], input, textarea, select, h1, h2, h3, p, label, li, [role]";
const DRAG_PLACES: i32 = 8;

pub struct Preview(pub HtmlIFrameElement);

impl Preview {
    /// The preview's document. A page from elsewhere gives none: the browser keeps it to itself.
    fn document(&self) -> Result<Document, String> {
        self.0.content_document().ok_or("this preview belongs to another site, and a browser lets no page look into or press another's".into())
    }

    fn look(&self) -> Result<Seen, String> {
        let document = self.document()?;
        let (width, height) = (self.0.client_width() as f64, self.0.client_height() as f64);
        let list = document.query_selector_all(WORTH_READING).map_err(said)?;
        let focused = document.active_element();
        let mut elements = Vec::new();
        for place in 0..list.length() {
            let Some(found) = list.get(place).map(|node| node.unchecked_into::<HtmlElement>()) else { continue };
            let is_focused = focused.as_ref() == Some(found.as_ref());
            elements.extend(read(&found, elements.len() + 1, is_focused));
        }
        // No picture: its places are the frame's own, one to one.
        let frame = Frame { window: Rect { x: 0.0, y: 0.0, width, height }, width, height };
        Ok(Seen { app: app(document.title()), frame, elements, picture: None })
    }

    async fn step(&self, step: &Step, stop: &Stop) -> Result<(), String> {
        let document = self.document()?;
        match step {
            Step::Move { at } => pointer(&document, "pointermove", "mousemove", *at, 0)?,
            Step::Click { at, times } => {
                for _ in 0..*times {
                    stop.check()?;
                    pointer(&document, "pointerdown", "mousedown", *at, 1)?;
                    let under = under(&document, *at)?;
                    under.focus().map_err(said)?;
                    pointer(&document, "pointerup", "mouseup", *at, 0)?;
                    under.click();
                }
                if *times == 2 {
                    send(&under(&document, *at)?, &mouse("dblclick", *at, 0)?)?;
                }
            }
            Step::Drag { from, to } => {
                pointer(&document, "pointerdown", "mousedown", *from, 1)?;
                for part in 1..=DRAG_PLACES {
                    stop.check()?;
                    let part = part as f64 / DRAG_PLACES as f64;
                    let at = Point { x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part };
                    pointer(&document, "pointermove", "mousemove", at, 1)?;
                    pause(8).await;
                }
                pointer(&document, "pointerup", "mouseup", *to, 0)?;
            }
            Step::Scroll { at, lines } => scroll(&under(&document, *at)?, *lines as f64 * 16.0),
            Step::Type { words } => {
                for letter in words.chars() {
                    stop.check()?;
                    let field = focused(&document)?;
                    key(&field, "keydown", &letter.to_string())?;
                    write(&field, |words| words.push(letter))?;
                    key(&field, "keyup", &letter.to_string())?;
                    pause(8).await;
                }
            }
            Step::Key { key: named } => press(&focused(&document)?, *named)?,
        }
        // The page draws what changed.
        pause(50).await;
        Ok(())
    }
}

impl Body for Preview {
    fn see(&mut self) -> Soon<'_, Result<Seen, String>> {
        Box::pin(async { self.look() })
    }

    fn act<'a>(&'a mut self, step: &'a Step, _seen: &'a Seen, stop: &'a Stop) -> Soon<'a, Result<(), String>> {
        Box::pin(self.step(step, stop))
    }
}

fn read(from: &HtmlElement, number: usize, is_focused: bool) -> Option<Element> {
    let box_ = from.get_bounding_client_rect();
    let at = Rect { x: box_.x(), y: box_.y(), width: box_.width(), height: box_.height() };
    if at.width <= 0.0 || at.height <= 0.0 {
        return None;
    }
    let kind = from.get_attribute("type").unwrap_or_default();
    let is_secret = kind == "password";
    let role = match (from.tag_name().as_str(), kind.as_str()) {
        ("BUTTON", _) | ("INPUT", "submit" | "button") => "button".to_string(),
        ("INPUT", "password") => "password field".into(),
        ("INPUT", "checkbox") => "check box".into(),
        ("INPUT", "range") => "slider".into(),
        ("INPUT", _) => "text field".into(),
        ("TEXTAREA", _) => "text area".into(),
        ("SELECT", _) => "menu".into(),
        ("A", _) => "link".into(),
        _ => from.get_attribute("role").unwrap_or("words".into()),
    };
    let label = || from.unchecked_ref::<HtmlInputElement>().labels().and_then(|labels| labels.get(0)).and_then(|label| label.text_content());
    let is_field = matches!(from.tag_name().as_str(), "INPUT" | "TEXTAREA");
    let named = from.get_attribute("aria-label").or_else(|| if is_field { label() } else { from.text_content() }).or_else(|| from.get_attribute("placeholder"));
    let name = named.unwrap_or_default().trim().to_string();
    let value = if is_field && !is_secret { value(from) } else { String::new() };
    Some(Element { number, role, name, value, at, is_secret, is_focused })
}

// A frame's elements are of the frame's own classes, not this page's, so `instanceof` (dyn_into) says no
// to all of them: they are told apart by their tag.
fn value(of: &HtmlElement) -> String {
    match of.tag_name().as_str() {
        "INPUT" => of.unchecked_ref::<HtmlInputElement>().value(),
        "TEXTAREA" => of.unchecked_ref::<HtmlTextAreaElement>().value(),
        _ => String::new(),
    }
}

/// Changes what a field holds and tells the page, as the browser does after a key.
fn write(field: &HtmlElement, change: impl FnOnce(&mut String)) -> Result<(), String> {
    let mut words = value(field);
    change(&mut words);
    match field.tag_name().as_str() {
        "INPUT" => field.unchecked_ref::<HtmlInputElement>().set_value(&words),
        "TEXTAREA" => field.unchecked_ref::<HtmlTextAreaElement>().set_value(&words),
        // An app that draws its own fields has heard the key itself.
        _ => return Ok(()),
    }
    let options = EventInit::new();
    options.set_bubbles(true);
    send(field, &Event::new_with_event_init_dict("input", &options).map_err(said)?)
}

fn press(field: &HtmlElement, named: Key) -> Result<(), String> {
    let name = match named {
        Key::Return => "Enter",
        Key::Tab => "Tab",
        Key::Delete => "Backspace",
        Key::Left => "ArrowLeft",
        Key::Right => "ArrowRight",
        Key::Up => "ArrowUp",
        Key::Down => "ArrowDown",
        Key::SelectAll | Key::Undo => return Err("a page cannot press that for itself".into()),
    };
    key(field, "keydown", name)?;
    if named == Key::Delete {
        write(field, |words| {
            words.pop();
        })?;
    }
    key(field, "keyup", name)
}

fn focused(document: &Document) -> Result<HtmlElement, String> {
    document.active_element().map(|found| found.unchecked_into()).ok_or("nothing in the preview has the cursor".into())
}

fn under(document: &Document, at: Point) -> Result<HtmlElement, String> {
    document.element_from_point(at.x as f32, at.y as f32).map(|found| found.unchecked_into()).ok_or("nothing is at that place".into())
}

fn scroll(from: &HtmlElement, by: f64) {
    let mut at: Option<web_sys::Element> = Some(from.clone().into());
    while let Some(part) = at {
        let before = part.scroll_top();
        part.set_scroll_top(before + by as i32);
        if part.scroll_top() != before {
            return;
        }
        at = part.parent_element();
    }
}

/// Both of the browser's kinds: apps listen for one or the other.
fn pointer(document: &Document, name: &str, older: &str, at: Point, buttons: u16) -> Result<(), String> {
    let to = under(document, at)?;
    let options = PointerEventInit::new();
    options.set_bubbles(true);
    options.set_client_x(at.x as i32);
    options.set_client_y(at.y as i32);
    options.set_buttons(buttons);
    options.set_pointer_id(1);
    options.set_is_primary(true);
    options.set_pointer_type("mouse");
    send(&to, &PointerEvent::new_with_event_init_dict(name, &options).map_err(said)?)?;
    send(&to, &mouse(older, at, buttons)?)
}

fn mouse(name: &str, at: Point, buttons: u16) -> Result<MouseEvent, String> {
    let options = MouseEventInit::new();
    options.set_bubbles(true);
    options.set_client_x(at.x as i32);
    options.set_client_y(at.y as i32);
    options.set_buttons(buttons);
    MouseEvent::new_with_mouse_event_init_dict(name, &options).map_err(said)
}

fn key(to: &HtmlElement, name: &str, key: &str) -> Result<(), String> {
    let options = KeyboardEventInit::new();
    options.set_bubbles(true);
    options.set_key(key);
    send(to, &KeyboardEvent::new_with_keyboard_event_init_dict(name, &options).map_err(said)?)
}

fn send(to: &HtmlElement, event: &impl AsRef<Event>) -> Result<(), String> {
    // Whether the page let its own default happen is the page's business.
    to.dispatch_event(event.as_ref()).map(|_| ()).map_err(said)
}

fn said(problem: JsValue) -> String {
    format!("the browser refused: {problem:?}")
}
